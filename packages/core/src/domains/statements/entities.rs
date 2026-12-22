use std::fmt;
use std::str::FromStr;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domains::statements::period::Period;
use crate::ports::statement_reader::StatementReading;
use crate::shared::dates::DateRange;
use crate::shared::errors::DomainError;
use crate::shared::types::UserId;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFormat {
    Pdf,
    Csv,
    Xlsx,
    Zip,
    Txt,
    /// Transactions read from the other files, in the ledger's own CSV format.
    Transactions,
}

/// The files that transactions can come from, the best one first: a workbook has every value in a
/// cell of its own, and a bank's CSV can be a shorter export.
pub const SOURCES: [FileFormat; 4] = [
    FileFormat::Transactions,
    FileFormat::Xlsx,
    FileFormat::Pdf,
    FileFormat::Csv,
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementFileInfo {
    pub format: FileFormat,
    pub size: u64,
}

/// One period of an account, with the files that the owner has for it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Statement {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub account_id: Uuid,
    pub period: Period,
    /// The days it covers.
    pub range: DateRange,
    /// The days come from the period and not from the statement itself.
    pub approximate: bool,
    pub opening_balance: Option<i64>,
    pub closing_balance: Option<i64>,
    pub transactions_synced: bool,
    pub import_id: Option<Uuid>,
    pub files: Vec<StatementFileInfo>,
    pub created_at: Timestamp,
}

impl StatementFileInfo {
    pub fn exists() -> DomainError {
        DomainError::business_rule(
            "A file already exists for that period.",
            "STATEMENT_FILE_EXISTS",
        )
    }
}

impl Statement {
    pub fn new(user_id: UserId, account_id: Uuid, period: Period, now: Timestamp) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            account_id,
            period,
            range: period.range(),
            approximate: !period.is_annual(),
            opening_balance: None,
            closing_balance: None,
            transactions_synced: false,
            import_id: None,
            files: Vec::new(),
            created_at: now,
        }
    }

    /// Takes over what a new file says, unless a better file already said it.
    pub fn describe(&mut self, reading: &StatementReading, format: FileFormat) {
        let is_best = !SOURCES
            .iter()
            .take_while(|source| **source != format)
            .any(|source| self.has(*source));
        let choose = |new: Option<i64>, old: Option<i64>| {
            if is_best { new.or(old) } else { old.or(new) }
        };
        self.opening_balance = choose(reading.opening_balance, self.opening_balance);
        self.closing_balance = choose(reading.closing_balance, self.closing_balance);
        if let Some(range) = reading.range
            && (is_best || self.approximate)
        {
            self.range = range;
            self.approximate = reading.approximate;
        }
    }

    pub fn has(&self, format: FileFormat) -> bool {
        self.files.iter().any(|file| file.format == format)
    }
}

impl FileFormat {
    pub const ALL: [Self; 6] = [
        Self::Pdf,
        Self::Csv,
        Self::Xlsx,
        Self::Zip,
        Self::Txt,
        Self::Transactions,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Zip => "zip",
            Self::Txt => "txt",
            Self::Transactions => "transactions",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Csv | Self::Transactions => "text/csv; charset=utf-8",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Zip => "application/zip",
            Self::Txt => "text/plain; charset=utf-8",
        }
    }

    pub fn file_name(self, period: Period) -> String {
        match self {
            Self::Transactions => format!("transactions-{period}.csv"),
            _ => format!("{period}.{self}"),
        }
    }
}

impl fmt::Display for FileFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for FileFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|format| format.as_str() == value)
            .ok_or_else(|| value.to_owned())
    }
}
