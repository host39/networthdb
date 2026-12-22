use async_trait::async_trait;
use networthdb_core::domains::mail::entities::MailSource;
use networthdb_core::domains::mail::repositories::MailSourceRepository;
use networthdb_core::{DomainResult, UserId};
use uuid::Uuid;

use crate::store::Store;
use crate::store::records::{self, Kind};

#[async_trait]
impl MailSourceRepository for Store {
    async fn list(&self, user: UserId) -> DomainResult<Vec<MailSource>> {
        self.read("store.sources.list.failed", move |connection| {
            records::all(connection, user)
        })
        .await
    }

    async fn save(&self, source: &MailSource) -> DomainResult<()> {
        let source = source.clone();
        self.write("store.sources.save.failed", move |connection| {
            records::put(connection, &source)?;
            Ok(())
        })
        .await
    }

    async fn delete(&self, _: UserId, id: Uuid) -> DomainResult<()> {
        self.write("store.sources.delete.failed", move |connection| {
            records::delete(connection, Kind::MailSource, id)?;
            Ok(())
        })
        .await
    }
}
