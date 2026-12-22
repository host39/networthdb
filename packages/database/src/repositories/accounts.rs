use std::sync::Arc;

use async_trait::async_trait;
use jiff_sqlx::{Date, Timestamp, ToSqlx};
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::{DomainError, DomainResult, SecretBox, UserId};
use sqlx::postgres::PgQueryResult;
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::{failed, seal_context, unreadable};

const COLUMN: &str = "accounts.secrets";
const INSERT: &str = "INSERT INTO accounts (created_at, updated_at, opening_date, closing_date, id,
  user_id, account_type, bank, variant, label, secrets)
  VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)";

#[derive(Clone)]
pub struct SqlxAccountRepository {
    pool: DbPool,
    secrets: Arc<dyn SecretBox>,
}

#[derive(FromRow)]
pub(super) struct AccountRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    opening_date: Date,
    closing_date: Option<Date>,
    id: Uuid,
    account_type: String,
    bank: String,
    variant: Option<String>,
    label: String,
    secrets: Vec<u8>,
}

impl SqlxAccountRepository {
    pub fn new(pool: DbPool, secrets: Arc<dyn SecretBox>) -> Self {
        Self { pool, secrets }
    }

    pub(super) fn account(&self, user: UserId, row: AccountRow) -> DomainResult<Account> {
        let key = "database.accounts.read.failed";
        let context = seal_context(COLUMN, user, row.id);
        let secrets = self.secrets.open(&row.secrets, &context)?;
        Ok(Account {
            id: row.id,
            user_id: user,
            account_type: row
                .account_type
                .parse()
                .map_err(|value| unreadable(key, value))?,
            bank: row.bank,
            variant: row.variant,
            label: row.label,
            opening_date: row.opening_date.to_jiff(),
            closing_date: row.closing_date.map(Date::to_jiff),
            secrets: serde_json::from_slice(&secrets)
                .map_err(|error| DomainError::internal(key, error))?,
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        })
    }

    fn sealed(&self, account: &Account) -> DomainResult<Vec<u8>> {
        let secrets = serde_json::to_vec(&account.secrets)
            .map_err(|error| DomainError::internal("database.accounts.seal.failed", error))?;
        let context = seal_context(COLUMN, account.user_id, account.id);
        self.secrets.seal(&secrets, &context)
    }

    pub(super) async fn insert_into(
        &self,
        connection: &mut PgConnection,
        account: &Account,
    ) -> DomainResult<Result<PgQueryResult, sqlx::Error>> {
        self.write(connection, INSERT, account).await
    }

    async fn write(
        &self,
        executor: impl PgExecutor<'_>,
        sql: &'static str,
        account: &Account,
    ) -> DomainResult<Result<PgQueryResult, sqlx::Error>> {
        let secrets = self.sealed(account)?;
        Ok(sqlx::query(sql)
            .bind(account.created_at.to_sqlx())
            .bind(account.updated_at.to_sqlx())
            .bind(account.opening_date.to_sqlx())
            .bind(account.closing_date.map(ToSqlx::to_sqlx))
            .bind(account.id)
            .bind(account.user_id.uuid())
            .bind(account.account_type.as_str())
            .bind(&account.bank)
            .bind(&account.variant)
            .bind(&account.label)
            .bind(secrets)
            .execute(executor)
            .await)
    }
}

#[async_trait]
impl AccountRepository for SqlxAccountRepository {
    async fn list(&self, user: UserId) -> DomainResult<Vec<Account>> {
        let rows: Vec<AccountRow> =
            sqlx::query_as("SELECT * FROM accounts WHERE user_id = $1 ORDER BY created_at, id")
                .bind(user.uuid())
                .fetch_all(&self.pool)
                .await
                .map_err(failed("database.accounts.list.failed"))?;
        rows.into_iter()
            .map(|row| self.account(user, row))
            .collect()
    }

    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Option<Account>> {
        let row: Option<AccountRow> =
            sqlx::query_as("SELECT * FROM accounts WHERE user_id = $1 AND id = $2")
                .bind(user.uuid())
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(failed("database.accounts.get.failed"))?;
        row.map(|row| self.account(user, row)).transpose()
    }

    async fn insert(&self, account: &Account) -> DomainResult<()> {
        self.write(&self.pool, INSERT, account)
            .await?
            .map_err(failed("database.accounts.insert.failed"))?;
        Ok(())
    }

    async fn insert_missing_system(&self, accounts: &[Account]) -> DomainResult<()> {
        for account in accounts {
            self.write(
                &self.pool,
                "INSERT INTO accounts (created_at, updated_at, opening_date, closing_date, id,
                   user_id, account_type, bank, variant, label, secrets)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                 ON CONFLICT DO NOTHING",
                account,
            )
            .await?
            .map_err(failed("database.accounts.insert-system.failed"))?;
        }
        Ok(())
    }

    async fn update(&self, account: &Account) -> DomainResult<()> {
        self.write(
            &self.pool,
            "UPDATE accounts SET created_at = $1, updated_at = $2, opening_date = $3,
               closing_date = $4, account_type = $7, bank = $8, variant = $9, label = $10,
               secrets = $11
             WHERE id = $5 AND user_id = $6",
            account,
        )
        .await?
        .map_err(failed("database.accounts.update.failed"))?;
        Ok(())
    }

    async fn delete(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM accounts WHERE user_id = $1 AND id = $2")
            .bind(user.uuid())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(failed("database.accounts.delete.failed"))?;
        Ok(())
    }
}
