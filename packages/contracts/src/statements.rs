use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// How the years of an account's statements are cut; fiscal years run from April to March.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum YearLayout {
    Calendar,
    Fiscal,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StatementFile {
    /// `pdf`, `csv`, `xlsx`, `xls` or `zip`.
    pub format: String,
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MailedStatement {
    pub id: Uuid,
    pub name: String,
    pub sender: String,
    pub sent: Option<Date>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Statement {
    pub id: Uuid,
    /// `2024-06`, `2024` or `FY24-2025`.
    pub period: String,
    pub from: Date,
    pub to: Date,
    /// The dates come from the period, not from the statement itself.
    pub approximate: bool,
    pub opening_balance: Option<i64>,
    pub closing_balance: Option<i64>,
    pub transactions_synced: bool,
    pub import_id: Option<Uuid>,
    pub files: Vec<StatementFile>,
    // The first days of the months the annual statement replaces, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub annual_months: Option<Vec<Date>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CalendarYear {
    pub year: String,
    /// The first day of each month.
    pub months: Vec<Date>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CoverageSegment {
    pub from: Date,
    pub to: Date,
    pub approximate: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CoverageGap {
    pub from: Date,
    pub to: Date,
    /// `null` when a balance next to the gap is unknown.
    pub balances_match: Option<bool>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum BalanceStatus {
    /// The month has no statement and the balances around it agree.
    Matched,
    /// The month has no statement and money moved in it.
    Mismatched,
    /// The month has a statement, whose balance does not continue the one next to it.
    Discontinuity,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BalanceGap {
    pub month: Date,
    pub status: BalanceStatus,
}

/// The statements of an account and the calendar they fill.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StatementOverview {
    /// From the opening date to the closing date, or today.
    pub from: Date,
    pub to: Date,
    pub layout: YearLayout,
    pub years: Vec<CalendarYear>,
    pub statements: Vec<Statement>,
    pub segments: Vec<CoverageSegment>,
    pub gaps: Vec<CoverageGap>,
    /// The first day of every month with a statement.
    pub covered_months: Vec<Date>,
    pub balance_gaps: Vec<BalanceGap>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UploadOutcome {
    pub statement: Statement,
    /// How many transactions entered the ledger. `null` when the upload brought no new ones: the
    /// file could not be read, or another file of the statement already did.
    pub transactions: Option<u64>,
}

/// A bank whose statements can be read.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SupportedBank {
    pub bank: String,
    /// The credit cards with a reader of their own; `default` serves all others. Empty when only
    /// the bank's account statements can be read.
    pub variants: Vec<String>,
}
