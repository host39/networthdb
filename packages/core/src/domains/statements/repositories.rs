use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::accounts::entities::Account;
use crate::domains::ledger::repositories::LedgerChange;
use crate::domains::statements::entities::{FileFormat, MailedStatement, Statement};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

pub struct NewStatementFile {
    pub statement: Statement,
    pub format: FileFormat,
    pub content: Vec<u8>,
}

#[derive(Default)]
pub struct StatementChange {
    pub before: Vec<Statement>,
    pub files: Vec<NewStatementFile>,
    pub metadata: Vec<Statement>,
    pub ledger: Vec<LedgerChange>,
    pub remove: Option<Uuid>,
    pub remove_file: Option<(Uuid, FileFormat)>,
    pub approve: Option<Uuid>,
}

pub const MAIL_QUEUE_FILES: i64 = 30;
pub const MAIL_QUEUE_BYTES: i64 = 128 * 1024 * 1024;
pub const MAIL_FILE_BYTES: usize = 20 * 1024 * 1024;

pub fn mail_queue_full() -> DomainError {
    DomainError::business_rule(
        "Review pending mail attachments before fetching more statements.",
        "STATEMENT_MAIL_QUEUE_FULL",
    )
}

#[async_trait]
pub trait StatementRepository: Send + Sync {
    /// Every statement of the account by its first day.
    async fn list(&self, user: UserId, account: Uuid) -> DomainResult<Vec<Statement>>;
    /// Saves the statement, new or changed, and adds one file to it. A second file of a format is
    /// a business rule error with the code `STATEMENT_FILE_EXISTS`.
    async fn add_file(
        &self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()>;
    /// Locks the account and checks that the account and its statements still match the plan.
    /// Stores the files and all ledger changes in the same transaction.
    async fn apply(&self, account: &Account, change: StatementChange) -> DomainResult<()>;
    /// Returns false when the same file is already awaiting review.
    async fn stage_mail(
        &self,
        user: UserId,
        account: Uuid,
        mail: MailedStatement,
        digest: [u8; 32],
        content: Vec<u8>,
    ) -> DomainResult<bool>;
    async fn pending_mail(&self, user: UserId, account: Uuid)
    -> DomainResult<Vec<MailedStatement>>;
    async fn mailed_file(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
    ) -> DomainResult<Option<(MailedStatement, Vec<u8>)>>;
    async fn discard_mail(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<bool>;
    async fn file(
        &self,
        user: UserId,
        statement: Uuid,
        format: FileFormat,
    ) -> DomainResult<Option<Vec<u8>>>;
}
