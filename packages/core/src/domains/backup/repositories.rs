use async_trait::async_trait;

use crate::domains::backup::books::Books;
use crate::domains::statements::entities::{FileFormat, Statement};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

#[async_trait]
pub trait BackupRepository: Send + Sync {
    /// Every record as of one moment.
    async fn read(&self, user: UserId) -> DomainResult<Books>;
    /// Whether the owner has entered anything.
    async fn has_records(&self, user: UserId) -> DomainResult<bool>;
    /// Puts `books` in place of every record of their owner. Nothing changes before the commit.
    async fn replace(&self, user: UserId, books: &Books) -> DomainResult<Box<dyn Restoration>>;
}

/// A restore that others do not see yet. Dropping it undoes it.
#[async_trait]
pub trait Restoration: Send {
    async fn add_file(
        &mut self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()>;
    async fn commit(self: Box<Self>) -> DomainResult<()>;
}
