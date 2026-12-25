use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::accounts::entities::Account;
use crate::domains::ledger::repositories::LedgerChange;
use crate::domains::statements::entities::{FileFormat, Statement};
use crate::shared::errors::DomainResult;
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
    pub coverage: Vec<Statement>,
    pub ledger: Vec<LedgerChange>,
    pub remove: Option<Uuid>,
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
    async fn file(
        &self,
        user: UserId,
        statement: Uuid,
        format: FileFormat,
    ) -> DomainResult<Option<Vec<u8>>>;
}
