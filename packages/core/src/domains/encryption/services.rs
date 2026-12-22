use std::sync::Arc;

use uuid::Uuid;

use crate::domains::encryption::entities::{
    Phase, SealedChange, SealedFile, SealedRecord, SealedState, wrong_phase,
};
use crate::domains::encryption::repositories::SealedRepository;
use crate::domains::mail::entities::MailSource;
use crate::domains::mail::repositories::MailSourceRepository;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

/// The most records in one request.
pub const MAX_RECORDS: usize = 2000;
/// A record holds one transaction, account or rule.
const MAX_RECORD_BYTES: usize = 256 * 1024;

#[derive(Clone)]
pub struct EncryptionService {
    repository: Arc<dyn SealedRepository>,
    sources: Arc<dyn MailSourceRepository>,
}

impl EncryptionService {
    pub fn new(
        repository: Arc<dyn SealedRepository>,
        sources: Arc<dyn MailSourceRepository>,
    ) -> Self {
        Self {
            repository,
            sources,
        }
    }

    pub async fn state(&self, user: UserId) -> DomainResult<Option<SealedState>> {
        self.repository.state(user).await
    }

    pub async fn records(&self, user: UserId, version: i64) -> DomainResult<Vec<SealedRecord>> {
        let limit = MAX_RECORDS as i64;
        self.repository.records(user, version, limit).await
    }

    pub async fn write(
        &self,
        user: UserId,
        changes: &[SealedChange],
    ) -> DomainResult<Vec<Option<i64>>> {
        let is_large = |change: &SealedChange| change.sealed.len() > MAX_RECORD_BYTES;
        if changes.len() > MAX_RECORDS || changes.iter().any(is_large) {
            return Err(DomainError::validation("These are too many records.")
                .with_context("max", MAX_RECORDS));
        }
        let mut records: Vec<_> = changes.iter().map(|item| (item.kind, item.id)).collect();
        records.sort_unstable();
        records.dedup();
        if records.len() < changes.len() {
            return Err(DomainError::validation("A record is there twice."));
        }
        let versions = self.repository.write(user, changes).await?;
        versions.ok_or_else(wrong_phase)
    }

    pub async fn file(&self, user: UserId, id: Uuid) -> DomainResult<SealedFile> {
        let file = self.repository.file(user, id).await?;
        file.ok_or_else(|| DomainError::not_found("File", id.to_string()))
    }

    pub async fn put_file(&self, user: UserId, id: Uuid, file: &SealedFile) -> DomainResult<()> {
        expect(self.repository.put_file(user, id, file).await?)
    }

    pub async fn delete_file(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        expect(self.repository.delete_file(user, id).await?)
    }

    /// Starts to seal and returns the mail sources, which no backup has. What another device has
    /// sealed so far is gone.
    pub async fn seal(&self, user: UserId) -> DomainResult<Vec<MailSource>> {
        expect(self.repository.seal(user).await?)?;
        self.sources.list(user).await
    }

    pub async fn finish_seal(&self, user: UserId) -> DomainResult<()> {
        if self.state(user).await?.map(|state| state.phase) == Some(Phase::Sealed) {
            // The answer to an earlier request was lost.
            return Ok(());
        }
        let missing = self.repository.unsealed(user).await?;
        if missing > 0 {
            return Err(DomainError::business_rule(
                "Some records are not encrypted yet. Start again.",
                "RECORDS_MISSING",
            )
            .with_context("records", missing));
        }
        expect(self.repository.finish_seal(user).await?)
    }

    pub async fn open(&self, user: UserId, version: i64) -> DomainResult<()> {
        expect(self.repository.open(user, version).await?)
    }

    pub async fn cancel_open(&self, user: UserId) -> DomainResult<()> {
        expect(self.repository.cancel_open(user).await?)
    }

    /// Goes back to plaintext while it is still complete.
    pub async fn cancel_seal(&self, user: UserId) -> DomainResult<()> {
        expect(self.repository.cancel_seal(user).await?)
    }

    /// Adds what a backup does not have, then deletes the sealed records.
    pub async fn finish_open(&self, user: UserId, sources: Vec<MailSource>) -> DomainResult<()> {
        for source in sources {
            let source = MailSource {
                user_id: user,
                ..source
            };
            self.sources.save(&source).await?;
        }
        expect(self.repository.finish_open(user).await?)
    }

    /// The key may only go once nothing is sealed with it.
    pub async fn check_disable(&self, user: UserId) -> DomainResult<()> {
        let state = self.state(user).await?;
        expect(state.is_none_or(|state| state.phase == Phase::Opened))
    }

    pub async fn forget(&self, user: UserId) -> DomainResult<()> {
        self.repository.forget(user).await
    }
}

fn expect(is_done: bool) -> DomainResult<()> {
    if is_done { Ok(()) } else { Err(wrong_phase()) }
}
