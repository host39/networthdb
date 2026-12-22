use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::mail::entities::{MailSource, SyncJob, SyncReport};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

#[async_trait]
pub trait MailSourceRepository: Send + Sync {
    /// Every source of the owner, the oldest first.
    async fn list(&self, user: UserId) -> DomainResult<Vec<MailSource>>;
    /// Inserts the source or replaces it.
    async fn save(&self, source: &MailSource) -> DomainResult<()>;
    async fn delete(&self, user: UserId, id: Uuid) -> DomainResult<()>;
}

#[async_trait]
pub trait SyncJobRepository: Send + Sync {
    /// The newest jobs of the owner.
    async fn list(&self, user: UserId, limit: i64) -> DomainResult<Vec<SyncJob>>;
    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Option<SyncJob>>;
    /// The last job of the account that completed.
    async fn last_completed(&self, user: UserId, account: Uuid) -> DomainResult<Option<SyncJob>>;
    /// Queues the job. A second active job of an account is a business rule error with the code
    /// `SYNC_ACTIVE`.
    async fn insert(&self, job: &SyncJob) -> DomainResult<()>;
    /// Starts the oldest queued job of an owner who has none running.
    async fn claim(&self) -> DomainResult<Option<SyncJob>>;
    /// Saves how far a running job is. `false` when it was cancelled meanwhile.
    async fn progress(&self, id: Uuid, report: &SyncReport) -> DomainResult<bool>;
    /// Saves the end of a running job. A cancelled one stays cancelled.
    async fn finish(&self, job: &SyncJob) -> DomainResult<()>;
    /// Cancels the job if it is active.
    async fn cancel(&self, user: UserId, id: Uuid, now: Timestamp) -> DomainResult<()>;
    /// Queues the jobs again that were running when the server stopped.
    async fn requeue(&self) -> DomainResult<u64>;
    /// Deletes the jobs that finished before `limit`.
    async fn purge(&self, limit: Timestamp) -> DomainResult<u64>;
}
