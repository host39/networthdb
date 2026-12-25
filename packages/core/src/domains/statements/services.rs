use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::{Account, MailRules};
use crate::domains::accounts::services::AccountService;
use crate::domains::ledger::services::{
    CsvRow, LedgerService, is_transactions_csv, parse_transactions,
};
use crate::domains::statements::coverage::Coverage;
use crate::domains::statements::entities::{FileFormat, SOURCES, Statement, StatementFileInfo};
use crate::domains::statements::period::{Period, YearLayout, months_in};
use crate::domains::statements::repositories::{
    NewStatementFile, StatementChange, StatementRepository,
};
use crate::ports::clock::Clock;
use crate::ports::statement_reader::{NamedFile, StatementReader, StatementReading, SupportedBank};
use crate::shared::dates::DateRange;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

#[derive(Clone, Debug)]
pub struct StatementUpload {
    pub file_name: String,
    pub content: Vec<u8>,
    /// `2024-06`, `2024` or `FY24-2025`. Only needed when the file does not say it.
    pub period: Option<String>,
    pub opening_balance: Option<i64>,
    pub closing_balance: Option<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CalendarYear {
    pub year: Period,
    /// The first day of each month from the opening of the account to its end.
    pub months: Vec<Date>,
}

/// The statements of an account and the calendar they fill.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatementOverview {
    pub account: Account,
    /// From the opening date to the closing date, or today.
    pub calendar: DateRange,
    pub layout: YearLayout,
    pub years: Vec<CalendarYear>,
    pub statements: Vec<Statement>,
    pub coverage: Coverage,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UploadOutcome {
    pub statement: Statement,
    /// How many transactions entered the ledger. `None` when the upload brought no new ones: the
    /// file could not be read, or another file of the statement already did.
    pub transactions: Option<usize>,
}

struct PendingFile {
    index: usize,
    format: FileFormat,
    content: Vec<u8>,
    reading: Option<StatementReading>,
}

impl PendingFile {
    fn new(
        index: usize,
        format: FileFormat,
        content: Vec<u8>,
        reading: Option<StatementReading>,
    ) -> Self {
        Self {
            index,
            format,
            content,
            reading,
        }
    }

    fn info(&self) -> StatementFileInfo {
        StatementFileInfo {
            format: self.format,
            size: self.content.len() as u64,
        }
    }
}

/// What became of a file that came by mail.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mailed {
    Stored,
    /// The statement has a file of this kind.
    Known,
    /// It is no statement of the account.
    Other,
}

#[derive(Clone)]
pub struct StatementService {
    statements: Arc<dyn StatementRepository>,
    reader: Arc<dyn StatementReader>,
    accounts: AccountService,
    ledger: LedgerService,
    clock: Arc<dyn Clock>,
}

impl StatementService {
    pub fn new(
        statements: Arc<dyn StatementRepository>,
        reader: Arc<dyn StatementReader>,
        accounts: AccountService,
        ledger: LedgerService,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            statements,
            reader,
            accounts,
            ledger,
            clock,
        }
    }

    pub async fn overview(&self, user: UserId, account: Uuid) -> DomainResult<StatementOverview> {
        let account = self.accounts.get(user, account).await?;
        let statements = if account.account_type.has_statements() {
            self.statements.list(user, account.id).await?
        } else {
            Vec::new()
        };
        let bank = account.bank.to_lowercase();
        let layout = match bank.as_str() {
            "hdfc" | "icici" => YearLayout::Fiscal,
            _ => YearLayout::Calendar,
        };
        // HDFC rounds the balances it prints.
        let tolerance = if bank == "hdfc" { 100 } else { 21 };
        let calendar = DateRange {
            from: account.opening_date,
            to: account.closing_date.unwrap_or_else(|| self.clock.today()),
        };
        let mut years: Vec<CalendarYear> = Vec::new();
        for month in months_in(calendar) {
            let year = layout.year_of(month);
            match years.last_mut() {
                Some(last) if last.year == year => last.months.push(month),
                _ => years.push(CalendarYear {
                    year,
                    months: vec![month],
                }),
            }
        }
        Ok(StatementOverview {
            coverage: Coverage::new(&statements, tolerance),
            account,
            calendar,
            layout,
            years,
            statements,
        })
    }

    /// The banks whose statements can be read.
    pub fn banks(&self) -> Vec<SupportedBank> {
        self.reader.banks()
    }

    /// Which mails carry the statements of the account, as far as its bank says.
    pub fn mail_rules(&self, account: &Account) -> MailRules {
        self.reader.mail_rules(account)
    }

    /// Stores the file, or each one in a ZIP archive, and brings its transactions into the ledger.
    /// Nothing is stored unless every file can be.
    pub async fn upload(
        &self,
        user: UserId,
        account: Uuid,
        upload: StatementUpload,
    ) -> DomainResult<Vec<UploadOutcome>> {
        let account = self.accounts.get(user, account).await?;
        account.check_has_statements()?;
        if upload.content.is_empty() {
            return Err(DomainError::validation("File is empty.").with_field("file"));
        }
        let period = upload.period.as_deref().map(parse_period).transpose()?;
        let is_archive = extension(&upload.file_name) == "zip";
        let files = if is_archive {
            self.reader.unpack(&account, upload.content).await?
        } else {
            vec![NamedFile {
                name: upload.file_name,
                content: upload.content,
            }]
        };
        let has_values = period.is_some()
            || upload.opening_balance.is_some()
            || upload.closing_balance.is_some();
        match files.len() {
            0 => {
                let message = "This archive has no statements in it.";
                return Err(DomainError::validation(message).with_field("file"));
            }
            1 => {}
            _ if has_values => {
                let message = "An archive with several statements takes no period or balance.";
                return Err(DomainError::validation(message).with_field("period"));
            }
            _ => {}
        }

        let before = self.statements.list(user, account.id).await?;
        let mut statements = before.clone();
        let mut pending = Vec::new();
        for file in files {
            let format = upload_format(&file.name)?;
            let is_annual = period.is_some_and(Period::is_annual);
            let reading = self
                .read(&account, format, is_annual, file.content.clone())
                .await?;
            let period = period
                .or_else(|| reading.as_ref().and_then(|reading| reading.period))
                .ok_or_else(|| no_period("This file does not say its period. Enter one."))?;
            let index = self.place(&account, &mut statements, period);
            let statement = &mut statements[index];
            if statement.has(format) {
                return Err(StatementFileInfo::exists());
            }
            if let Some(reading) = &reading {
                statement.describe(reading, format);
            }
            statement.opening_balance = upload.opening_balance.or(statement.opening_balance);
            statement.closing_balance = upload.closing_balance.or(statement.closing_balance);
            let reading = if period.is_annual() == is_annual {
                reading
            } else {
                self.read(&account, format, period.is_annual(), file.content.clone())
                    .await?
            };
            let file = PendingFile::new(index, format, file.content, reading);
            statement.files.push(file.info());
            pending.push(file);
        }
        self.add_files(&account, before, statements, pending).await
    }

    /// Stores a file that came by mail, or each one in a ZIP archive, unless it is there already.
    /// `annual` says that the mail brought the statement of a year. `month` is for a statement that
    /// does not say its own.
    pub async fn add_mailed(
        &self,
        account: &Account,
        file: NamedFile,
        annual: bool,
        month: Option<Period>,
    ) -> DomainResult<Vec<Mailed>> {
        let files = if extension(&file.name) == "zip" {
            self.reader.unpack(account, file.content).await?
        } else {
            vec![file]
        };
        let before = self.statements.list(account.user_id, account.id).await?;
        let mut statements = before.clone();
        let mut results = Vec::new();
        let mut pending = Vec::new();
        for file in files {
            let format = upload_format(&file.name)?;
            let reading = self
                .read(account, format, annual, file.content.clone())
                .await?;
            let Some(reading) = reading.filter(|reading| !reading.foreign) else {
                results.push(Mailed::Other);
                continue;
            };
            let has_values = !reading.rows.is_empty()
                || reading.opening_balance.is_some()
                || reading.closing_balance.is_some();
            let period = reading
                .period
                .or(month.filter(|_| has_values && !annual))
                .ok_or_else(|| {
                    no_period("This file does not say its period. Upload it yourself.")
                })?;
            let index = self.place(account, &mut statements, period);
            let statement = &mut statements[index];
            if statement.has(format) {
                results.push(Mailed::Known);
                continue;
            }
            statement.describe(&reading, format);
            let reading = if period.is_annual() == annual {
                Some(reading)
            } else {
                self.read(account, format, period.is_annual(), file.content.clone())
                    .await?
            };
            let file = PendingFile::new(index, format, file.content, reading);
            statement.files.push(file.info());
            pending.push(file);
            results.push(Mailed::Stored);
        }
        if !pending.is_empty() {
            self.add_files(account, before, statements, pending).await?;
        }
        Ok(results)
    }

    /// Reads the transactions of a stored statement again, in place of those it brought before.
    pub async fn sync(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<UploadOutcome> {
        let account = self.accounts.get(user, account).await?;
        let before = self.statements.list(user, account.id).await?;
        let mut statements = before.clone();
        let index = statements
            .iter()
            .position(|statement| statement.id == id)
            .ok_or_else(|| DomainError::not_found("Statement", id.to_string()))?;
        let (_, rows) = self
            .transactions(&account, index, &statements[index], &[])
            .await?
            .ok_or_else(|| {
                DomainError::validation("This statement has no file with transactions.")
            })?;
        let mut counts = self
            .commit(
                &account,
                before,
                &mut statements,
                Vec::new(),
                BTreeMap::from([(index, rows)]),
            )
            .await?;
        Ok(UploadOutcome {
            statement: statements.swap_remove(index),
            transactions: counts.remove(&index),
        })
    }

    /// The content of a file with the statement it belongs to.
    pub async fn download(
        &self,
        user: UserId,
        account: Uuid,
        statement: Uuid,
        format: FileFormat,
    ) -> DomainResult<(Statement, Vec<u8>)> {
        self.accounts.get(user, account).await?;
        let statement = self.statement(user, account, statement).await?;
        let content = self.statements.file(user, statement.id, format).await?;
        let content = content
            .ok_or_else(|| DomainError::not_found("StatementFile", statement.id.to_string()))?;
        Ok((statement, content))
    }

    /// The position of the statement for `period`, which is new when there was none.
    fn place(&self, account: &Account, statements: &mut Vec<Statement>, period: Period) -> usize {
        let found = statements
            .iter()
            .position(|statement| statement.period == period);
        found.unwrap_or_else(|| {
            let now = self.clock.now();
            statements.push(Statement::new(account.user_id, account.id, period, now));
            statements.len() - 1
        })
    }

    async fn add_files(
        &self,
        account: &Account,
        before: Vec<Statement>,
        mut statements: Vec<Statement>,
        mut pending: Vec<PendingFile>,
    ) -> DomainResult<Vec<UploadOutcome>> {
        pending.sort_by_key(|file| (!statements[file.index].period.is_annual(), file.index));
        let mut added = Vec::new();
        let mut replacements = BTreeMap::new();
        for files in pending.chunk_by(|left, right| left.index == right.index) {
            let index = files[0].index;
            if let Some((format, rows)) = self
                .transactions(account, index, &statements[index], files)
                .await?
                && files.iter().any(|file| file.format == format)
            {
                replacements.insert(index, rows);
            }
            added.push(index);
        }
        let mut counts = self
            .commit(account, before, &mut statements, pending, replacements)
            .await?;
        Ok(added
            .into_iter()
            .map(|index| UploadOutcome {
                statement: statements[index].clone(),
                transactions: counts.remove(&index),
            })
            .collect())
    }

    async fn commit(
        &self,
        account: &Account,
        before: Vec<Statement>,
        statements: &mut [Statement],
        pending: Vec<PendingFile>,
        replacements: BTreeMap<usize, Vec<CsvRow>>,
    ) -> DomainResult<BTreeMap<usize, usize>> {
        let mut edit = StatementChange {
            before,
            files: Vec::new(),
            ledger: Vec::new(),
        };
        let counts = self
            .prepare_changes(account, statements, &pending, replacements, &mut edit)
            .await?;
        for file in pending {
            let mut statement = statements[file.index].clone();
            // The ledger step links the import after the statement and file are inserted.
            statement.import_id = None;
            statement.transactions_synced = false;
            edit.files.push(NewStatementFile {
                statement,
                format: file.format,
                content: file.content,
            });
        }
        self.statements.apply(account, edit).await?;
        Ok(counts)
    }

    async fn prepare_changes(
        &self,
        account: &Account,
        statements: &mut [Statement],
        pending: &[PendingFile],
        mut replacements: BTreeMap<usize, Vec<CsvRow>>,
        edit: &mut StatementChange,
    ) -> DomainResult<BTreeMap<usize, usize>> {
        let changed_years: Vec<_> = replacements
            .keys()
            .filter_map(|&index| {
                let statement = &statements[index];
                statement.period.is_annual().then_some(statement.range)
            })
            .collect();
        for (index, statement) in statements.iter().enumerate() {
            let is_covered = !statement.period.is_annual()
                && statement.transactions_synced
                && changed_years
                    .iter()
                    .any(|range| range.overlaps(statement.range));
            if is_covered && !replacements.contains_key(&index) {
                let (_, rows) = self
                    .transactions(account, index, statement, pending)
                    .await?
                    .ok_or_else(|| {
                        DomainError::validation("A covered month has no readable statement.")
                            .with_context("period", statement.period.to_string())
                    })?;
                replacements.insert(index, rows);
            }
        }

        let years: Vec<_> = statements
            .iter()
            .enumerate()
            .filter_map(|(index, statement)| {
                let has_import = replacements.get(&index).map_or_else(
                    || statement.import_id.is_some(),
                    |rows| rows.iter().any(|row| row.change != 0),
                );
                (statement.period.is_annual() && has_import).then_some(statement.range)
            })
            .collect();
        let mut counts = BTreeMap::new();
        for (index, mut rows) in replacements {
            let statement = &mut statements[index];
            rows.retain(|row| {
                row.change != 0
                    && (statement.period.is_annual()
                        || !years.iter().any(|range| range.contains(row.date)))
            });
            let change = self
                .ledger
                .prepare_ingest(
                    account.user_id,
                    account.id,
                    statement.id,
                    statement.import_id,
                    rows,
                )
                .await?;
            counts.insert(index, change.insert.len());
            statement.import_id = change.add_import.as_ref().map(|import| import.id);
            statement.transactions_synced = true;
            edit.ledger.push(change);
        }
        for statement in statements {
            statement.files.sort_by_key(|file| file.format.as_str());
        }
        Ok(counts)
    }

    /// The rows of the first file that has any, and its format.
    async fn transactions(
        &self,
        account: &Account,
        index: usize,
        statement: &Statement,
        pending: &[PendingFile],
    ) -> DomainResult<Option<(FileFormat, Vec<CsvRow>)>> {
        let mut empty = None;
        for format in SOURCES {
            if !statement.has(format) {
                continue;
            }
            let staged = pending
                .iter()
                .find(|file| file.index == index && file.format == format);
            let reading = if let Some(staged) = staged {
                staged.reading.clone()
            } else {
                let content = self
                    .statements
                    .file(account.user_id, statement.id, format)
                    .await?;
                let content = content.ok_or_else(|| {
                    DomainError::not_found("StatementFile", statement.id.to_string())
                })?;
                self.read(account, format, statement.period.is_annual(), content)
                    .await?
            };
            match reading {
                Some(reading) if reading.rows.is_empty() => {
                    empty = empty.or(Some((format, reading.rows)));
                }
                Some(reading) => return Ok(Some((format, reading.rows))),
                None => {}
            }
        }
        Ok(empty)
    }

    async fn read(
        &self,
        account: &Account,
        format: FileFormat,
        annual: bool,
        content: Vec<u8>,
    ) -> DomainResult<Option<StatementReading>> {
        let reading = if let FileFormat::Csv = format
            && let Some(text) = transactions_text(&content)
        {
            Some(StatementReading {
                rows: parse_transactions(text)?,
                ..StatementReading::default()
            })
        } else {
            self.reader.read(account, format, annual, content).await?
        };
        // Before the file is stored: one that the ledger refuses could never be replaced.
        for row in reading.iter().flat_map(|reading| &reading.rows) {
            if row.change != 0 {
                let input = row.clone().into_input(account.id, Uuid::nil());
                input
                    .checked()
                    .map_err(|error| error.with_context("date", row.date.to_string()))?;
            }
        }
        Ok(reading)
    }

    async fn statement(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<Statement> {
        let statements = self.statements.list(user, account).await?;
        statements
            .into_iter()
            .find(|statement| statement.id == id)
            .ok_or_else(|| DomainError::not_found("Statement", id.to_string()))
    }
}

fn parse_period(value: &str) -> DomainResult<Period> {
    value.trim().parse().map_err(|_| {
        DomainError::validation("Period must look like 2024-06, 2024 or FY24-2025.")
            .with_field("period")
    })
}

fn no_period(message: &str) -> DomainError {
    DomainError::validation(message).with_field("period")
}

fn extension(file_name: &str) -> String {
    file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default()
}

fn upload_format(file_name: &str) -> DomainResult<FileFormat> {
    match extension(file_name).as_str() {
        "pdf" => Ok(FileFormat::Pdf),
        "csv" => Ok(FileFormat::Csv),
        "xlsx" => Ok(FileFormat::Xlsx),
        "xls" => Ok(FileFormat::Xls),
        _ => Err(DomainError::validation(
            "Only PDF, CSV, XLSX, XLS and ZIP files can be uploaded.",
        )
        .with_field("file")),
    }
}

/// `None` for a CSV file of a bank, in its own format.
fn transactions_text(content: &[u8]) -> Option<&str> {
    std::str::from_utf8(content)
        .ok()
        .filter(|text| is_transactions_csv(text))
}
