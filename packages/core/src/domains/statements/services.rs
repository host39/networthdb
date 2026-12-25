use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::{Account, MailRules};
use crate::domains::accounts::services::AccountService;
use crate::domains::ledger::repositories::LedgerChange;
use crate::domains::ledger::services::{LedgerService, is_transactions_csv, parse_transactions};
use crate::domains::statements::coverage::Coverage;
use crate::domains::statements::entities::{
    FileFormat, MailedStatement, SOURCES, Statement, StatementFileInfo,
};
use crate::domains::statements::period::{Period, YearLayout, months_in};
use crate::domains::statements::repositories::{
    MAIL_FILE_BYTES, NewStatementFile, StatementChange, StatementRepository,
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
    pub replace_empty_months: Vec<Date>,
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
        self.add_files(
            &account,
            StatementChange {
                before,
                ..StatementChange::default()
            },
            statements,
            pending,
            &upload.replace_empty_months,
        )
        .await
    }

    pub(crate) async fn stage_mailed(
        &self,
        account: &Account,
        file: NamedFile,
        sender: &str,
        sent: Option<Date>,
        annual: bool,
    ) -> DomainResult<Option<bool>> {
        let is_zip = extension(&file.name) == "zip";
        if !is_zip {
            upload_format(&file.name)?;
            if transactions_text(&file.content).is_some() {
                return Ok(None);
            }
        }
        if file.content.is_empty() || file.content.len() > MAIL_FILE_BYTES {
            return Err(
                DomainError::validation("The attachment exceeds the supported size.")
                    .with_field("file"),
            );
        }
        if file.name.len() > 255 || sender.len() > 320 {
            return Err(DomainError::validation(
                "The mail attachment could not be identified.",
            ));
        }
        let candidate = MailedStatement {
            id: Uuid::now_v7(),
            name: file.name,
            sender: sender.to_owned(),
            sent,
            annual,
            month: sent.map(Period::arriving_on),
        };
        let digest = self.reader.file_digest(&file.content);
        self.statements
            .stage_mail(account.user_id, account.id, candidate, digest, file.content)
            .await
            .map(Some)
    }

    pub async fn pending_mail(
        &self,
        user: UserId,
        account: Uuid,
    ) -> DomainResult<Vec<MailedStatement>> {
        self.accounts.get(user, account).await?;
        self.statements.pending_mail(user, account).await
    }

    pub async fn discard_mail(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<()> {
        self.accounts.get(user, account).await?;
        if self.statements.discard_mail(user, account, id).await? {
            Ok(())
        } else {
            Err(DomainError::not_found("MailedStatement", id.to_string()))
        }
    }

    pub async fn approve_mail(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
        replace_empty_months: &[Date],
    ) -> DomainResult<Vec<UploadOutcome>> {
        let account = self.accounts.get(user, account).await?;
        account.check_has_statements()?;
        let (mail, content) = self
            .statements
            .mailed_file(user, account.id, id)
            .await?
            .ok_or_else(|| DomainError::not_found("MailedStatement", id.to_string()))?;
        let files = if extension(&mail.name) == "zip" {
            self.reader.unpack(&account, content).await?
        } else {
            vec![NamedFile {
                name: mail.name,
                content,
            }]
        };
        let before = self.statements.list(user, account.id).await?;
        let mut statements = before.clone();
        let mut pending = Vec::new();
        let mut known = false;
        for file in files {
            let format = upload_format(&file.name)?;
            if transactions_text(&file.content).is_some() {
                continue;
            }
            let reading = self
                .read(&account, format, mail.annual, file.content.clone())
                .await?;
            let Some(reading) = reading.filter(|reading| !reading.foreign) else {
                continue;
            };
            let has_values = !reading.rows.is_empty()
                || reading.opening_balance.is_some()
                || reading.closing_balance.is_some();
            let period = reading
                .period
                .or(mail.month.filter(|_| has_values && !mail.annual))
                .ok_or_else(|| {
                    no_period("This file does not say its period. Upload it yourself.")
                })?;
            let index = self.place(&account, &mut statements, period);
            let statement = &mut statements[index];
            if statement.has(format) {
                known = true;
                continue;
            }
            statement.describe(&reading, format);
            let reading = if period.is_annual() == mail.annual {
                Some(reading)
            } else {
                self.read(&account, format, period.is_annual(), file.content.clone())
                    .await?
            };
            let file = PendingFile::new(index, format, file.content, reading);
            statement.files.push(file.info());
            pending.push(file);
        }
        if pending.is_empty() && !known {
            return Err(DomainError::validation(
                "This mail has no readable statement for this account.",
            ));
        }
        let edit = StatementChange {
            before,
            approve: Some(id),
            ..StatementChange::default()
        };
        self.add_files(&account, edit, statements, pending, replace_empty_months)
            .await
    }

    /// Reads the transactions of a stored statement again, in place of those it brought before.
    pub async fn sync(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
        replace_empty_months: &[Date],
    ) -> DomainResult<UploadOutcome> {
        let account = self.accounts.get(user, account).await?;
        let before = self.statements.list(user, account.id).await?;
        let mut statements = before.clone();
        let index = statement_index(&statements, id)?;
        let (_, reading) = self
            .transactions(&account, index, &statements[index], &[])
            .await?
            .ok_or_else(|| {
                DomainError::validation("This statement has no file with transactions.")
            })?;
        let mut counts = self
            .commit(
                &account,
                StatementChange {
                    before,
                    ..StatementChange::default()
                },
                &mut statements,
                Vec::new(),
                BTreeMap::from([(index, reading)]),
                replace_empty_months,
            )
            .await?;
        Ok(UploadOutcome {
            statement: statements.swap_remove(index),
            transactions: counts.remove(&index),
        })
    }

    /// Removes the statement and its rows, bringing back months that the year superseded.
    pub async fn delete(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<()> {
        let account = self.accounts.get(user, account).await?;
        let before = self.statements.list(user, account.id).await?;
        let index = statement_index(&before, id)?;
        self.delete_period(&account, before, index).await
    }

    /// Discards one format. Other files stay available and the ledger can fall back to them.
    pub async fn delete_file(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
        format: FileFormat,
        replace_empty_months: &[Date],
    ) -> DomainResult<()> {
        let account = self.accounts.get(user, account).await?;
        let before = self.statements.list(user, account.id).await?;
        let index = statement_index(&before, id)?;
        if !before[index].has(format) {
            return Err(DomainError::not_found("StatementFile", id.to_string()));
        }
        if before[index].files.len() == 1 {
            return self.delete_period(&account, before, index).await;
        }
        let mut statements = before.clone();
        let statement = &mut statements[index];
        statement.files.retain(|file| file.format != format);
        let source = self.transactions(&account, index, statement, &[]).await?;
        let mut change = StatementChange {
            before,
            remove_file: Some((id, format)),
            ..StatementChange::default()
        };
        let outranks_removed = source.as_ref().is_some_and(|(source, reading)| {
            !reading.rows.is_empty()
                && SOURCES
                    .iter()
                    .take_while(|candidate| **candidate != format)
                    .any(|candidate| candidate == source)
        });
        let mut replacements = BTreeMap::new();
        if !outranks_removed {
            statement.range = statement.period.range();
            statement.approximate = !statement.period.is_annual();
            statement.annual_months = None;
            statement.opening_balance = None;
            statement.closing_balance = None;
            let reading = if let Some((source, reading)) = source {
                statement.describe(&reading, source);
                reading
            } else {
                StatementReading::default()
            };
            change.metadata.push(statement.clone());
            replacements.insert(index, reading);
        }
        self.commit(
            &account,
            change,
            &mut statements,
            Vec::new(),
            replacements,
            replace_empty_months,
        )
        .await?;
        Ok(())
    }

    async fn delete_period(
        &self,
        account: &Account,
        before: Vec<Statement>,
        index: usize,
    ) -> DomainResult<()> {
        let mut statements = before.clone();
        let removed = statements.remove(index);
        let change = StatementChange {
            before,
            ledger: vec![LedgerChange {
                remove_import: removed.import_id,
                ..LedgerChange::default()
            }],
            remove: Some(removed.id),
            ..StatementChange::default()
        };
        self.commit(
            account,
            change,
            &mut statements,
            Vec::new(),
            BTreeMap::new(),
            &[],
        )
        .await?;
        Ok(())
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
        edit: StatementChange,
        mut statements: Vec<Statement>,
        mut pending: Vec<PendingFile>,
        replace_empty_months: &[Date],
    ) -> DomainResult<Vec<UploadOutcome>> {
        pending.sort_by_key(|file| (!statements[file.index].period.is_annual(), file.index));
        let mut added = Vec::new();
        let mut replacements = BTreeMap::new();
        for files in pending.chunk_by(|left, right| left.index == right.index) {
            let index = files[0].index;
            if let Some((format, reading)) = self
                .transactions(account, index, &statements[index], files)
                .await?
                && files.iter().any(|file| file.format == format)
            {
                replacements.insert(index, reading);
            }
            added.push(index);
        }
        let mut counts = self
            .commit(
                account,
                edit,
                &mut statements,
                pending,
                replacements,
                replace_empty_months,
            )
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
        mut edit: StatementChange,
        statements: &mut [Statement],
        pending: Vec<PendingFile>,
        replacements: BTreeMap<usize, StatementReading>,
        replace_empty_months: &[Date],
    ) -> DomainResult<BTreeMap<usize, usize>> {
        let counts = self
            .prepare_changes(
                account,
                statements,
                &pending,
                replacements,
                &mut edit,
                replace_empty_months,
            )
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
        mut replacements: BTreeMap<usize, StatementReading>,
        edit: &mut StatementChange,
        replace_empty_months: &[Date],
    ) -> DomainResult<BTreeMap<usize, usize>> {
        self.prepare_coverage(
            account,
            statements,
            pending,
            &mut replacements,
            edit,
            replace_empty_months,
        )
        .await?;
        let years = self
            .annual_sources(account, statements, &replacements)
            .await?;
        let mut counts = BTreeMap::new();
        for (index, reading) in replacements {
            let mut rows = reading.rows;
            let statement = &mut statements[index];
            rows.retain(|row| {
                row.change != 0
                    && (statement.period.is_annual()
                        || !years.iter().any(|(range, months)| {
                            range.contains(row.date) && months.contains(&row.date.first_of_month())
                        }))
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

    async fn prepare_coverage(
        &self,
        account: &Account,
        statements: &mut [Statement],
        pending: &[PendingFile],
        replacements: &mut BTreeMap<usize, StatementReading>,
        edit: &mut StatementChange,
        replace_empty_months: &[Date],
    ) -> DomainResult<()> {
        let mut changed_ranges = Vec::new();
        let mut changed_years = Vec::new();
        let previous_years: Vec<_> = edit
            .before
            .iter()
            .filter(|statement| statement.period.is_annual() && statement.import_id.is_some())
            .collect();
        if let Some(removed) = previous_years
            .iter()
            .find(|statement| Some(statement.id) == edit.remove)
        {
            changed_ranges.push(removed.range);
        }
        for (&index, reading) in replacements.iter() {
            let statement = &mut statements[index];
            if !statement.period.is_annual() {
                continue;
            }
            if let Some(previous) = previous_years
                .iter()
                .find(|previous| previous.id == statement.id)
            {
                changed_ranges.push(previous.range);
            }
            let months = represented_months(reading);
            if let Some((range, approximate)) = annual_range(reading) {
                statement.range = range;
                statement.approximate = approximate;
            }
            if !months.is_empty() {
                changed_ranges.push(statement.range);
            }
            changed_years.push((index, months));
        }
        for (index, statement) in statements.iter().enumerate() {
            let is_covered = !statement.period.is_annual()
                && statement.transactions_synced
                && changed_ranges
                    .iter()
                    .any(|range| range.overlaps(statement.range));
            if is_covered && !replacements.contains_key(&index) {
                let (_, reading) = self
                    .transactions(account, index, statement, pending)
                    .await?
                    .ok_or_else(|| {
                        DomainError::validation("A covered month has no readable statement.")
                            .with_context("period", statement.period.to_string())
                    })?;
                replacements.insert(index, reading);
            }
        }

        let empty_months: BTreeSet<_> = replacements
            .iter()
            .filter(|(index, _)| {
                let statement = &statements[**index];
                !statement.period.is_annual()
                    && (statement.import_id.is_some()
                        || pending.iter().any(|file| file.index == **index))
            })
            .flat_map(|(_, reading)| &reading.rows)
            .filter_map(|row| {
                let month = row.date.first_of_month();
                (row.change != 0
                    && changed_years.iter().any(|(index, months)| {
                        !months.is_empty()
                            && statements[*index].range.contains(row.date)
                            && !months.contains(&month)
                    })
                    && !previous_years.iter().any(|year| {
                        year.range.contains(row.date)
                            && year
                                .annual_months
                                .as_ref()
                                .is_none_or(|months| months.contains(&month))
                    }))
                .then_some(month)
            })
            .collect();

        if !empty_months
            .iter()
            .all(|month| replace_empty_months.contains(month))
        {
            let months: Vec<_> = empty_months
                .into_iter()
                .map(|month| month.strftime("%Y-%m").to_string())
                .collect();
            return Err(DomainError::business_rule(
                "The annual statement has no transactions for some months that already have rows.",
                "STATEMENT_EMPTY_MONTHS",
            )
            .with_context("months", months));
        }

        for (index, mut months) in changed_years {
            let has_rows = !months.is_empty();
            let statement = &mut statements[index];
            let within = |month: &Date| {
                (statement.range.from.first_of_month()..=statement.range.to.first_of_month())
                    .contains(month)
            };
            if has_rows {
                months.extend(empty_months.iter().copied().filter(within));
                // Reading the same source again preserves empty months already approved for it.
                if !pending.iter().any(|file| file.index == index)
                    && let Some(previous) = &statement.annual_months
                {
                    months.extend(previous.iter().copied().filter(within));
                }
            }
            statement.annual_months = Some(months.into_iter().collect());
            edit.metadata.push(statement.clone());
        }
        Ok(())
    }

    async fn annual_sources(
        &self,
        account: &Account,
        statements: &[Statement],
        replacements: &BTreeMap<usize, StatementReading>,
    ) -> DomainResult<Vec<(DateRange, BTreeSet<Date>)>> {
        let monthly_dates: BTreeSet<_> = replacements
            .iter()
            .filter(|(index, _)| !statements[**index].period.is_annual())
            .flat_map(|(_, reading)| reading.rows.iter().map(|row| row.date))
            .collect();
        let mut years = Vec::new();
        for (index, statement) in statements.iter().enumerate() {
            let has_import = replacements.get(&index).map_or_else(
                || statement.import_id.is_some(),
                |reading| reading.rows.iter().any(|row| row.change != 0),
            );
            if !statement.period.is_annual() || !has_import {
                continue;
            }
            if monthly_dates
                .range(statement.range.from..)
                .next()
                .is_none_or(|date| *date > statement.range.to)
            {
                continue;
            }
            if let Some(months) = &statement.annual_months {
                years.push((statement.range, months.iter().copied().collect()));
                continue;
            }
            // Older accounts did not remember which months the year had. Read the file before
            // suppressing transactions that may never have been covered by it.
            let (_, reading) = self
                .transactions(account, index, statement, &[])
                .await?
                .ok_or_else(|| {
                    DomainError::validation("The annual statement could not be read.")
                        .with_context("period", statement.period.to_string())
                })?;
            if let Some((range, _)) = annual_range(&reading) {
                years.push((range, represented_months(&reading)));
            }
        }
        Ok(years)
    }

    /// The rows of the first file that has any, and its format.
    async fn transactions(
        &self,
        account: &Account,
        index: usize,
        statement: &Statement,
        pending: &[PendingFile],
    ) -> DomainResult<Option<(FileFormat, StatementReading)>> {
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
                    empty = empty.or(Some((format, reading)));
                }
                Some(reading) => return Ok(Some((format, reading))),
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

fn statement_index(statements: &[Statement], id: Uuid) -> DomainResult<usize> {
    statements
        .iter()
        .position(|statement| statement.id == id)
        .ok_or_else(|| DomainError::not_found("Statement", id.to_string()))
}

fn represented_months(reading: &StatementReading) -> BTreeSet<Date> {
    reading
        .rows
        .iter()
        .filter(|row| row.change != 0)
        .map(|row| row.date.first_of_month())
        .collect()
}

fn annual_range(reading: &StatementReading) -> Option<(DateRange, bool)> {
    if let Some(range) = reading.range.filter(|_| !reading.approximate) {
        return Some((range, false));
    }
    let dates = || {
        reading
            .rows
            .iter()
            .filter(|row| row.change != 0)
            .map(|row| row.date)
    };
    let from = dates().min()?;
    let to = dates().max()?;
    Some((DateRange { from, to }, true))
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
