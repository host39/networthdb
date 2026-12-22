use async_trait::async_trait;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::{DomainResult, UserId};
use uuid::Uuid;

use crate::store::Store;
use crate::store::records::{self, Kind};

#[async_trait]
impl AccountRepository for Store {
    async fn list(&self, user: UserId) -> DomainResult<Vec<Account>> {
        self.read("store.accounts.list.failed", move |connection| {
            records::all(connection, user)
        })
        .await
    }

    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Option<Account>> {
        self.read("store.accounts.get.failed", move |connection| {
            records::get(connection, user, id)
        })
        .await
    }

    async fn insert(&self, account: &Account) -> DomainResult<()> {
        let account = account.clone();
        self.write("store.accounts.insert.failed", move |connection| {
            records::put(connection, &account)?;
            Ok(())
        })
        .await
    }

    async fn insert_missing_system(&self, accounts: &[Account]) -> DomainResult<()> {
        let accounts = accounts.to_vec();
        let key = "store.accounts.insert-system.failed";
        self.write(key, move |connection| {
            for account in accounts {
                let known: Vec<Account> = records::all(connection, account.user_id)?;
                let is_known = |known: &Account| known.account_type == account.account_type;
                if !known.iter().any(is_known) {
                    records::put(connection, &account)?;
                }
            }
            Ok(())
        })
        .await
    }

    async fn update(&self, account: &Account) -> DomainResult<()> {
        let account = account.clone();
        self.write("store.accounts.update.failed", move |connection| {
            records::replace(connection, &account)
        })
        .await
    }

    async fn delete(&self, _: UserId, id: Uuid) -> DomainResult<()> {
        self.write("store.accounts.delete.failed", move |connection| {
            records::delete(connection, Kind::Account, id)?;
            Ok(())
        })
        .await
    }
}
