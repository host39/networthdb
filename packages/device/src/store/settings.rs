use async_trait::async_trait;
use networthdb_core::domains::settings::SettingsRepository;
use networthdb_core::{DomainResult, UserId};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::StoreResult;
use crate::store::records::{self, Kind};

/// There is one record of this kind.
const ID: Uuid = Uuid::nil();

#[async_trait]
impl SettingsRepository for Store {
    async fn get(&self, _: UserId) -> DomainResult<Option<Map<String, Value>>> {
        self.read("store.settings.get.failed", get).await
    }

    async fn put(&self, _: UserId, settings: &Map<String, Value>) -> DomainResult<()> {
        let settings = settings.clone();
        self.write("store.settings.put.failed", move |connection| {
            put(connection, &settings)
        })
        .await
    }
}

pub fn get(connection: &Connection) -> StoreResult<Option<Map<String, Value>>> {
    let value: Option<String> = connection
        .prepare_cached("SELECT value FROM records WHERE kind = ? AND live = 1")?
        .query_row([Kind::Settings as i64], |row| row.get(0))
        .optional()?;
    Ok(value
        .map(|value| serde_json::from_str(&value))
        .transpose()?)
}

pub fn put(connection: &Connection, settings: &Map<String, Value>) -> StoreResult<()> {
    let value = serde_json::to_string(settings)?;
    records::touch(connection, Kind::Settings, ID, Some(&value))?;
    Ok(())
}
