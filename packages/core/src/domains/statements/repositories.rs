use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::statements::entities::{FileFormat, Statement};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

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
    async fn file(
        &self,
        user: UserId,
        statement: Uuid,
        format: FileFormat,
    ) -> DomainResult<Option<Vec<u8>>>;
}
