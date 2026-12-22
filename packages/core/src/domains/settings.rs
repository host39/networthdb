//! Client settings: one JSON object per owner that the server only stores.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value};

use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

const MAX_BYTES: usize = 16 * 1024;

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, user: UserId) -> DomainResult<Option<Map<String, Value>>>;
    async fn put(&self, user: UserId, settings: &Map<String, Value>) -> DomainResult<()>;
}

#[derive(Clone)]
pub struct SettingsService {
    repository: Arc<dyn SettingsRepository>,
}

impl SettingsService {
    pub fn new(repository: Arc<dyn SettingsRepository>) -> Self {
        Self { repository }
    }

    pub async fn get(&self, user: UserId) -> DomainResult<Map<String, Value>> {
        Ok(self.repository.get(user).await?.unwrap_or_default())
    }

    pub async fn put(&self, user: UserId, settings: &Map<String, Value>) -> DomainResult<()> {
        let size = serde_json::to_vec(settings).map_or(usize::MAX, |bytes| bytes.len());
        if size > MAX_BYTES {
            return Err(
                DomainError::validation("Settings are too large.").with_context("max", MAX_BYTES)
            );
        }
        self.repository.put(user, settings).await
    }
}
