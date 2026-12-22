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
use crate::domains::statements::repositories::StatementRepository;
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

        let mut statements = self.statements.list(user, account.id).await?;
        let mut additions: Vec<(usize, FileFormat, Vec<u8>)> = Vec::new();
        for file in files {
            let format = upload_format(&file.name)?;
            let is_annual = period.is_some_and(Period::is_annual);
            let reading = self
                .read(&account, format, is_annual, file.content.clone())
                .await?
                .unwrap_or_default();
            let period = period
                .or(reading.period)
                .ok_or_else(|| no_period("This file does not say its period. Enter one."))?;
            let index = self.place(&account, &mut statements, period);
            let statement = &mut statements[index];
            let is_added = |(other, added, _): &(usize, FileFormat, Vec<u8>)| {
                (*other, *added) == (index, format)
            };
            if statement.has(format) || additions.iter().any(is_added) {
                return Err(StatementFileInfo::exists());
            }
            statement.describe(&reading, format);
            statement.opening_balance = upload.opening_balance.or(statement.opening_balance);
            statement.closing_balance = upload.closing_balance.or(statement.closing_balance);
            additions.push((index, format, file.content));
        }

        for (index, format, content) in &additions {
            self.statements
                .add_file(&statements[*index], *format, content)
                .await?;
        }
        // A year goes first: what it covers is left out of its months.
        additions.sort_by_key(|(index, _, _)| (!statements[*index].period.is_annual(), *index));
        let mut outcomes = Vec::new();
        for added in additions.chunk_by(|left, right| left.0 == right.0) {
            let id = statements[added[0].0].id;
            let formats: Vec<FileFormat> = added.iter().map(|(_, format, _)| *format).collect();
            outcomes.push(UploadOutcome {
                transactions: self.bring_in(&account, id, &formats).await?,
                statement: self.statement(user, account.id, id).await?,
            });
        }
        Ok(outcomes)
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
        let mut results = Vec::new();
        for file in files {
            results.push(self.add_mailed_file(account, file, annual, month).await?);
        }
        Ok(results)
    }

    async fn add_mailed_file(
        &self,
        account: &Account,
        file: NamedFile,
        annual: bool,
        month: Option<Period>,
    ) -> DomainResult<Mailed> {
        let format = upload_format(&file.name)?;
        let reading = self
            .read(account, format, annual, file.content.clone())
            .await?;
        let Some(reading) = reading.filter(|reading| !reading.foreign) else {
            return Ok(Mailed::Other);
        };
        let has_values = !reading.rows.is_empty()
            || reading.opening_balance.is_some()
            || reading.closing_balance.is_some();
        let period = reading
            .period
            .or(month.filter(|_| has_values && !annual))
            .ok_or_else(|| no_period("This file does not say its period. Upload it yourself."))?;
        let mut statements = self.statements.list(account.user_id, account.id).await?;
        let index = self.place(account, &mut statements, period);
        let statement = &mut statements[index];
        if statement.has(format) {
            return Ok(Mailed::Known);
        }
        statement.describe(&reading, format);
        self.statements
            .add_file(statement, format, &file.content)
            .await?;
        self.bring_in(account, statement.id, &[format]).await?;
        Ok(Mailed::Stored)
    }

    /// Reads the transactions of a stored statement again, in place of those it brought before.
    pub async fn sync(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<UploadOutcome> {
        let account = self.accounts.get(user, account).await?;
        self.statement(user, account.id, id).await?;
        let (_, rows) = self.transactions(&account, id).await?.ok_or_else(|| {
            DomainError::validation("This statement has no file with transactions.")
        })?;
        let count = self.ingest(&account, id, rows).await?;
        Ok(UploadOutcome {
            statement: self.statement(user, account.id, id).await?,
            transactions: Some(count),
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

    /// Brings the transactions of a statement into the ledger when they come from one of its new
    /// files.
    async fn bring_in(
        &self,
        account: &Account,
        id: Uuid,
        added: &[FileFormat],
    ) -> DomainResult<Option<usize>> {
        match self.transactions(account, id).await? {
            Some((format, rows)) if added.contains(&format) => {
                self.ingest(account, id, rows).await.map(Some)
            }
            _ => Ok(None),
        }
    }

    /// Replaces what a statement brought into the ledger. Months leave out what the statement of a
    /// year has, whichever came first.
    async fn ingest(&self, account: &Account, id: Uuid, rows: Vec<CsvRow>) -> DomainResult<usize> {
        let user = account.user_id;
        let statement = self.statement(user, account.id, id).await?;
        let count = self.replace(&statement, rows).await?;
        if statement.period.is_annual() {
            for month in self.statements.list(user, account.id).await? {
                let is_covered = !month.period.is_annual()
                    && month.transactions_synced
                    && month.range.overlaps(statement.range);
                if is_covered && let Some((_, rows)) = self.transactions(account, month.id).await? {
                    self.replace(&month, rows).await?;
                }
            }
        }
        Ok(count)
    }

    async fn replace(&self, statement: &Statement, mut rows: Vec<CsvRow>) -> DomainResult<usize> {
        let (user, account) = (statement.user_id, statement.account_id);
        if !statement.period.is_annual() {
            let statements = self.statements.list(user, account).await?;
            let years: Vec<DateRange> = statements
                .iter()
                // A year that nothing could be read from replaces nothing.
                .filter(|other| other.period.is_annual() && other.import_id.is_some())
                .map(|year| year.range)
                .collect();
            rows.retain(|row| !years.iter().any(|year| year.contains(row.date)));
        }
        rows.retain(|row| row.change != 0);
        self.ledger
            .ingest(user, account, statement.id, statement.import_id, rows)
            .await
    }

    /// The rows of the first file that has any, and its format.
    async fn transactions(
        &self,
        account: &Account,
        id: Uuid,
    ) -> DomainResult<Option<(FileFormat, Vec<CsvRow>)>> {
        let statement = self.statement(account.user_id, account.id, id).await?;
        let mut empty = None;
        for format in SOURCES {
            if !statement.has(format) {
                continue;
            }
            let content = self.statements.file(account.user_id, id, format).await?;
            let content = content.unwrap_or_default();
            let is_annual = statement.period.is_annual();
            match self.read(account, format, is_annual, content).await? {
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
