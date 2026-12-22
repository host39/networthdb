use std::sync::Arc;

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::Account;
use crate::domains::accounts::services::AccountService;
use crate::domains::ledger::services::{
    CsvRow, LedgerService, is_transactions_csv, parse_transactions,
};
use crate::domains::statements::coverage::Coverage;
use crate::domains::statements::entities::{FileFormat, Statement};
use crate::domains::statements::period::{Period, YearLayout, months_in};
use crate::domains::statements::repositories::StatementRepository;
use crate::ports::clock::Clock;
use crate::shared::dates::DateRange;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

#[derive(Clone, Debug)]
pub struct StatementUpload {
    pub file_name: String,
    pub content: Vec<u8>,
    /// `2024-06`, `2024` or `FY24-2025`.
    pub period: String,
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
    /// How many transactions entered the ledger. `None` when the file is not in the ledger's CSV
    /// format, so nothing could be read from it.
    pub transactions: Option<usize>,
}

#[derive(Clone)]
pub struct StatementService {
    statements: Arc<dyn StatementRepository>,
    accounts: AccountService,
    ledger: LedgerService,
    clock: Arc<dyn Clock>,
}

impl StatementService {
    pub fn new(
        statements: Arc<dyn StatementRepository>,
        accounts: AccountService,
        ledger: LedgerService,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            statements,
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

    /// Stores the file. Transactions of a CSV file in the ledger's format enter the ledger.
    pub async fn upload(
        &self,
        user: UserId,
        account: Uuid,
        upload: StatementUpload,
    ) -> DomainResult<UploadOutcome> {
        let account = self.accounts.get(user, account).await?;
        account.check_has_statements()?;
        let format = upload_format(&upload.file_name)?;
        if upload.content.is_empty() {
            return Err(DomainError::validation("File is empty.").with_field("file"));
        }
        let period: Period = upload.period.trim().parse().map_err(|_| {
            DomainError::validation("Period must look like 2024-06, 2024 or FY24-2025.")
                .with_field("period")
        })?;
        let rows = match format {
            FileFormat::Csv => transactions_text(&upload.content)
                .map(parse_transactions)
                .transpose()?,
            _ => None,
        };

        let existing = self.statements.list(user, account.id).await?;
        let mut statement = existing
            .into_iter()
            .find(|statement| statement.period == period)
            .unwrap_or_else(|| Statement::new(user, account.id, period, self.clock.now()));
        statement.opening_balance = upload.opening_balance.or(statement.opening_balance);
        statement.closing_balance = upload.closing_balance.or(statement.closing_balance);
        self.statements
            .add_file(&statement, format, &upload.content)
            .await?;

        let transactions = match rows {
            Some(rows) => Some(self.ingest(&statement, rows).await?),
            None => None,
        };
        Ok(UploadOutcome {
            statement: self.statement(user, account.id, statement.id).await?,
            transactions,
        })
    }

    /// Reads the transactions of a stored statement again, in place of those it brought before.
    pub async fn sync(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<UploadOutcome> {
        self.accounts.get(user, account).await?;
        let statement = self.statement(user, account, id).await?;
        for format in [FileFormat::Transactions, FileFormat::Csv] {
            let Some(content) = self.statements.file(user, id, format).await? else {
                continue;
            };
            let Some(text) = transactions_text(&content) else {
                continue;
            };
            let count = self.ingest(&statement, parse_transactions(text)?).await?;
            return Ok(UploadOutcome {
                statement: self.statement(user, account, id).await?,
                transactions: Some(count),
            });
        }
        Err(DomainError::validation(
            "This statement has no file with transactions.",
        ))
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

    async fn ingest(&self, statement: &Statement, rows: Vec<CsvRow>) -> DomainResult<usize> {
        self.ledger
            .ingest(
                statement.user_id,
                statement.account_id,
                statement.id,
                statement.import_id,
                rows,
            )
            .await
    }

    async fn statement(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<Statement> {
        let statements = self.statements.list(user, account).await?;
        statements
            .into_iter()
            .find(|statement| statement.id == id)
            .ok_or_else(|| DomainError::not_found("Statement", id.to_string()))
    }
}

fn upload_format(file_name: &str) -> DomainResult<FileFormat> {
    let extension = file_name.rsplit_once('.').map(|(_, extension)| extension);
    match extension.map(str::to_lowercase).as_deref() {
        Some("pdf") => Ok(FileFormat::Pdf),
        Some("csv") => Ok(FileFormat::Csv),
        _ => Err(
            DomainError::validation("Only PDF and CSV files can be uploaded.").with_field("file"),
        ),
    }
}

/// `None` for a CSV file of a bank, in its own format.
fn transactions_text(content: &[u8]) -> Option<&str> {
    std::str::from_utf8(content)
        .ok()
        .filter(|text| is_transactions_csv(text))
}
