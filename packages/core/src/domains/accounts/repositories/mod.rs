use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::accounts::entities::Account;
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

#[async_trait]
pub trait AccountRepository: Send + Sync {
    /// Every account of `user`, system accounts included.
    async fn list(&self, user: UserId) -> DomainResult<Vec<Account>>;
    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Option<Account>>;
    async fn insert(&self, account: &Account) -> DomainResult<()>;
    /// Adds the system accounts `user` does not have yet, also when two requests race.
    async fn insert_missing_system(&self, accounts: &[Account]) -> DomainResult<()>;
    async fn update(&self, account: &Account) -> DomainResult<()>;
    /// Deletes the account with its transactions and statements.
    async fn delete(&self, user: UserId, id: Uuid) -> DomainResult<()>;
}
