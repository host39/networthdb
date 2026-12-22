use std::fmt;
use std::str::FromStr;

use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::statements::period::Period;
use crate::shared::dates::DateRange;
use crate::shared::types::UserId;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FileFormat {
    Pdf,
    Csv,
    Zip,
    Txt,
    /// Transactions read from the other files, in the ledger's own CSV format.
    Transactions,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StatementFileInfo {
    pub format: FileFormat,
    pub size: u64,
}

/// One period of an account, with the files that the owner has for it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Statement {
    pub id: Uuid,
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

impl Statement {
    pub fn new(user_id: UserId, account_id: Uuid, period: Period, now: Timestamp) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            account_id,
            period,
            range: period.range(),
            approximate: true,
            opening_balance: None,
            closing_balance: None,
            transactions_synced: false,
            import_id: None,
            files: Vec::new(),
            created_at: now,
        }
    }

    pub fn has(&self, format: FileFormat) -> bool {
        self.files.iter().any(|file| file.format == format)
    }
}

impl FileFormat {
    pub const ALL: [Self; 5] = [
        Self::Pdf,
        Self::Csv,
        Self::Zip,
        Self::Txt,
        Self::Transactions,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Csv => "csv",
            Self::Zip => "zip",
            Self::Txt => "txt",
            Self::Transactions => "transactions",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Csv | Self::Transactions => "text/csv; charset=utf-8",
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
