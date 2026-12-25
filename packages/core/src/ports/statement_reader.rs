use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::domains::accounts::entities::{Account, MailRules};
use crate::domains::ledger::services::CsvRow;
use crate::domains::statements::entities::FileFormat;
use crate::domains::statements::period::Period;
use crate::shared::dates::DateRange;
use crate::shared::errors::DomainResult;

/// A bank whose statements can be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SupportedBank {
    pub bank: &'static str,
    /// The credit cards with a reader of their own. `default` serves all others. Empty when only
    /// the bank's account statements can be read.
    pub variants: Vec<&'static str>,
}

/// What a statement says about itself.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct StatementReading {
    pub period: Option<Period>,
    pub range: Option<DateRange>,
    /// The statement only says its last day.
    pub approximate: bool,
    pub opening_balance: Option<i64>,
    pub closing_balance: Option<i64>,
    pub rows: Vec<CsvRow>,
    /// The text names another account, or breaks the text rules of this one. Only matters for files
    /// that nobody picked.
    pub foreign: bool,
}

/// A file with its name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedFile {
    pub name: String,
    pub content: Vec<u8>,
}

/// Reads the files that banks send. Protected ones open with the passwords of the account.
#[async_trait]
pub trait StatementReader: Send + Sync {
    fn banks(&self) -> Vec<SupportedBank>;

    /// Which mails carry the statements of such an account.
    fn mail_rules(&self, account: &Account) -> MailRules;
    fn file_digest(&self, content: &[u8]) -> [u8; 32];

    /// `None` when nothing reads this kind of file of the account's bank. `annual` says that the
    /// file is known to cover a year.
    async fn read(
        &self,
        account: &Account,
        format: FileFormat,
        annual: bool,
        content: Vec<u8>,
    ) -> DomainResult<Option<StatementReading>>;

    /// The statement files of a ZIP archive.
    async fn unpack(&self, account: &Account, archive: Vec<u8>) -> DomainResult<Vec<NamedFile>>;
}
