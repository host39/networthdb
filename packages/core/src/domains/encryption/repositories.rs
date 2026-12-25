use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::encryption::entities::{SealedChange, SealedFile, SealedRecord, SealedState};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

/// What happened when the device asked to finish sealing.
pub enum FinishSeal {
    Done,
    WrongPhase,
    Missing(u64),
}

/// Sealed records and files, and the way between them and the plaintext. A change that does not
/// fit the phase of the account answers `false` or `None` and does nothing.
#[async_trait]
pub trait SealedRepository: Send + Sync {
    /// `None` for an account that is not encrypted.
    async fn state(&self, user: UserId) -> DomainResult<Option<SealedState>>;

    /// The records after `version`, in the order of their versions.
    async fn records(
        &self,
        user: UserId,
        version: i64,
        limit: i64,
    ) -> DomainResult<Vec<SealedRecord>>;

    /// The new version of each record, or `None` where the server has another than the base.
    async fn write(
        &self,
        user: UserId,
        changes: &[SealedChange],
    ) -> DomainResult<Option<Vec<Option<i64>>>>;

    async fn file(&self, user: UserId, id: Uuid) -> DomainResult<Option<SealedFile>>;
    async fn put_file(&self, user: UserId, id: Uuid, file: &SealedFile) -> DomainResult<bool>;
    async fn delete_file(&self, user: UserId, id: Uuid) -> DomainResult<bool>;

    /// Starts to seal, from nothing. Not when the plaintext is gone.
    async fn seal(&self, user: UserId) -> DomainResult<bool>;
    /// Checks completeness and removes plaintext in the same transaction. Repeating a finished
    /// request succeeds.
    async fn finish_seal(&self, user: UserId) -> DomainResult<FinishSeal>;
    /// Deletes the sealed records and files while the plaintext is still there.
    async fn cancel_seal(&self, user: UserId) -> DomainResult<bool>;

    /// Starts to bring the plaintext back, if `version` is the last one.
    async fn open(&self, user: UserId, version: i64) -> DomainResult<bool>;
    /// Deletes the plaintext again.
    async fn cancel_open(&self, user: UserId) -> DomainResult<bool>;
    /// Deletes the sealed records and files.
    async fn finish_open(&self, user: UserId) -> DomainResult<bool>;

    /// Forgets that the account was encrypted.
    async fn forget(&self, user: UserId) -> DomainResult<()>;
}
