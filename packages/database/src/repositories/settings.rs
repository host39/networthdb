use async_trait::async_trait;
use networthdb_core::domains::settings::SettingsRepository;
use networthdb_core::{DomainResult, UserId};
use serde_json::{Map, Value};
use sqlx::types::Json;

use crate::DbPool;
use crate::repositories::failed;

#[derive(Clone)]
pub struct SqlxSettingsRepository {
    pool: DbPool,
}

impl SqlxSettingsRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettingsRepository for SqlxSettingsRepository {
    async fn get(&self, user: UserId) -> DomainResult<Option<Map<String, Value>>> {
        let settings: Option<Json<Map<String, Value>>> =
            sqlx::query_scalar("SELECT settings FROM client_settings WHERE user_id = $1")
                .bind(user.uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(failed("database.settings.get.failed"))?;
        Ok(settings.map(|Json(settings)| settings))
    }

    async fn put(&self, user: UserId, settings: &Map<String, Value>) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO client_settings (updated_at, user_id, settings) VALUES (now(), $1, $2)
             ON CONFLICT (user_id) DO UPDATE SET updated_at = now(), settings = $2",
        )
        .bind(user.uuid())
        .bind(Json(settings))
        .execute(&self.pool)
        .await
        .map_err(failed("database.settings.put.failed"))?;
        Ok(())
    }
}
