//! The statement files of the Node version: `<user>/.vault/<year>/<type>/<account>/<file>`, with
//! `<type>/<account>/metadata.json` about the statements of each account.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use networthdb_core::BoxError;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::statements::entities::{FileFormat, Statement, StatementFileInfo};
use networthdb_core::domains::statements::period::{Period, YearLayout};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::shared::money::parse_amount;
use serde::Deserialize;
use uuid::Uuid;

use crate::crypto::OldKey;

const SEALED_SUFFIX: &str = ".nwenc";
const METADATA: &str = "metadata.json";
const FORMATS: [FileFormat; 4] = [
    FileFormat::Pdf,
    FileFormat::Txt,
    FileFormat::Csv,
    FileFormat::Transactions,
];

pub struct Vault {
    root: PathBuf,
    key: Option<OldKey>,
    /// Every file, without the suffix of the sealed ones. Reading a file takes it out.
    unread: BTreeSet<String>,
}

pub struct OldStatement {
    pub statement: Statement,
    pub files: Vec<(FileFormat, Vec<u8>)>,
}

#[derive(Deserialize)]
struct Metadata {
    statements: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    statement_date: String,
    opening_balance: Option<String>,
    closing_balance: Option<String>,
    period_start: Option<String>,
    period_end: Option<String>,
    period_approximate: bool,
    transactions_synced: bool,
    transactions_import_id: Option<Uuid>,
}

impl Vault {
    pub fn open(filestore: &Path, user: Uuid, key: Option<OldKey>) -> Result<Self, BoxError> {
        let root = filestore.join(user.to_string()).join(".vault");
        let mut unread = BTreeSet::new();
        if root.is_dir() {
            collect(&root, "", key.is_some(), &mut unread)?;
        }
        Ok(Self { root, key, unread })
    }

    pub fn statements(
        &mut self,
        account: &Account,
        now: Timestamp,
        notes: &mut Vec<String>,
    ) -> Result<Vec<OldStatement>, BoxError> {
        let folder = format!("{}/{}", account.account_type, account.id);
        let Some(metadata) = self.take(&format!("{folder}/{METADATA}"))? else {
            return Ok(Vec::new());
        };
        let metadata: Metadata = serde_json::from_slice(&metadata)?;
        let mut statements = Vec::with_capacity(metadata.statements.len());
        for entry in metadata.statements {
            let name = &entry.statement_date;
            let Ok(stored) = name.parse::<Period>() else {
                notes.push(format!(
                    "account {}: statement {name} was left out, its period is unknown",
                    account.id
                ));
                continue;
            };
            let mut files = Vec::new();
            for format in FORMATS {
                if let Some(content) = self.take(&path(&folder, stored, format))? {
                    files.push((format, content));
                }
            }
            if files.is_empty() {
                notes.push(format!(
                    "account {}: statement {name} was left out, it has no files",
                    account.id
                ));
                continue;
            }
            let mut statement = entry.statement(account, stored, now, notes)?;
            statement.files = files
                .iter()
                .map(|(format, content)| StatementFileInfo {
                    format: *format,
                    size: content.len() as u64,
                })
                .collect();
            statement.files.sort_by_key(|file| file.format.as_str());
            statements.push(OldStatement { statement, files });
        }
        Ok(statements)
    }

    /// The files that no statement lists.
    pub fn unread(self) -> impl Iterator<Item = String> {
        self.unread.into_iter()
    }

    fn take(&mut self, relative: &str) -> Result<Option<Vec<u8>>, BoxError> {
        if !self.unread.remove(relative) {
            return Ok(None);
        }
        let content = match &self.key {
            Some(key) => key.open(&std::fs::read(
                self.root.join(format!("{relative}{SEALED_SUFFIX}")),
            )?)?,
            None => std::fs::read(self.root.join(relative))?,
        };
        Ok(Some(content))
    }
}

impl Entry {
    fn statement(
        &self,
        account: &Account,
        stored: Period,
        now: Timestamp,
        notes: &mut Vec<String>,
    ) -> Result<Statement, BoxError> {
        let mut statement = Statement::new(account.user_id, account.id, covered(stored)?, now);
        if let (Some(from), Some(to)) = (day(&self.period_start)?, day(&self.period_end)?)
            && from <= to
        {
            statement.range = DateRange { from, to };
            statement.approximate = self.period_approximate;
        }
        let mut balance = |value: &Option<String>| {
            let amount = parse_amount(value.as_deref()?).ok();
            if amount.is_none() {
                notes.push(format!(
                    "account {}: a balance of statement {stored} is not a number and was left empty",
                    account.id
                ));
            }
            amount
        };
        statement.opening_balance = balance(&self.opening_balance);
        statement.closing_balance = balance(&self.closing_balance);
        statement.transactions_synced = self.transactions_synced;
        statement.import_id = self.transactions_import_id;
        Ok(statement)
    }
}

/// The Node version named a monthly statement after the month it arrived in, this one after the
/// month it covers.
fn covered(stored: Period) -> Result<Period, BoxError> {
    Ok(match stored {
        Period::Month(month) => Period::Month(month.checked_sub(1.month())?),
        annual => annual,
    })
}

fn path(folder: &str, stored: Period, format: FileFormat) -> String {
    let (year, stem) = match stored {
        Period::Month(month) => (YearLayout::Fiscal.year_of(month), stored.to_string()),
        Period::FiscalYear(end) => (stored, end.to_string()),
        Period::CalendarYear(year) => (stored, year.to_string()),
    };
    match format {
        FileFormat::Transactions => format!("{year}/{folder}/transactions-{stem}.csv"),
        _ => format!("{year}/{folder}/{stem}.{format}"),
    }
}

/// Reads `31-01-2024`.
fn day(value: &Option<String>) -> Result<Option<Date>, BoxError> {
    let day = value.as_deref().map(|day| Date::strptime("%d-%m-%Y", day));
    Ok(day.transpose()?)
}

fn collect(
    directory: &Path,
    prefix: &str,
    sealed: bool,
    files: &mut BTreeSet<String>,
) -> Result<(), BoxError> {
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), &format!("{name}/"), sealed, files)?;
        } else if name.ends_with(SEALED_SUFFIX) != sealed {
            return Err(format!("{name} is not stored like the other files of its user.").into());
        } else {
            files.insert(name.trim_end_matches(SEALED_SUFFIX).to_owned());
        }
    }
    Ok(())
}
