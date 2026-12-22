use std::sync::Arc;

use async_trait::async_trait;
use jiff_sqlx::Timestamp;
use networthdb_core::domains::backup::books::{Books, damaged};
use networthdb_core::domains::backup::repositories::{BackupRepository, Restoration};
use networthdb_core::domains::ledger::entities::{Transaction, TransactionImport};
use networthdb_core::domains::statements::entities::{FileFormat, Statement};
use networthdb_core::{DomainError, DomainResult, SecretBox, UserId};
use serde_json::{Map, Value};
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection, PgTransaction, QueryBuilder};
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::accounts::{AccountRow, SqlxAccountRepository};
use crate::repositories::ledger::{self, TransactionRow};
use crate::repositories::rules::{self, GroupRow, RuleRow};
use crate::repositories::statements::{
    self as statement_rows, SqlxStatementRepository, StatementRow,
};
use crate::repositories::taxonomy::{self, CategoryRow, TagRow};
use crate::repositories::{failed, stale};

const READ: &str = "database.backup.read.failed";
const REPLACE: &str = "database.backup.replace.failed";
/// Rows in one statement.
const BATCH: usize = 5000;

#[derive(Clone)]
pub struct SqlxBackupRepository {
    pool: DbPool,
    accounts: SqlxAccountRepository,
    statements: SqlxStatementRepository,
}

struct SqlxRestoration {
    transaction: PgTransaction<'static>,
    statements: SqlxStatementRepository,
}

impl SqlxBackupRepository {
    pub fn new(pool: DbPool, secrets: Arc<dyn SecretBox>) -> Self {
        Self {
            accounts: SqlxAccountRepository::new(pool.clone(), Arc::clone(&secrets)),
            statements: SqlxStatementRepository::new(pool.clone(), secrets),
            pool,
        }
    }
}

async fn rows<T>(
    connection: &mut PgConnection,
    user: UserId,
    sql: &'static str,
) -> DomainResult<Vec<T>>
where
    T: for<'r> FromRow<'r, PgRow> + Send + Unpin,
{
    sqlx::query_as(sql)
        .bind(user.uuid())
        .fetch_all(connection)
        .await
        .map_err(failed(READ))
}

#[async_trait]
impl BackupRepository for SqlxBackupRepository {
    async fn read(&self, user: UserId) -> DomainResult<Books> {
        // Every query sees the database as the first one does.
        let begin = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";
        let mut transaction = self.pool.begin_with(begin).await.map_err(failed(READ))?;
        let connection = &mut *transaction;

        let sql = "SELECT * FROM accounts WHERE user_id = $1 ORDER BY created_at, id";
        let accounts: Vec<AccountRow> = rows(connection, user, sql).await?;
        let sql = "SELECT * FROM categories WHERE user_id = $1
                   ORDER BY parent_id NULLS FIRST, created_at, id";
        let categories: Vec<CategoryRow> = rows(connection, user, sql).await?;
        let sql = "SELECT * FROM tags WHERE user_id = $1 ORDER BY created_at, id";
        let tags: Vec<TagRow> = rows(connection, user, sql).await?;
        let sql = "SELECT * FROM rule_groups WHERE user_id = $1 ORDER BY created_at, id";
        let groups: Vec<GroupRow> = rows(connection, user, sql).await?;
        let sql = "SELECT * FROM rules WHERE user_id = $1 ORDER BY created_at, id";
        let rules: Vec<RuleRow> = rows(connection, user, sql).await?;
        let sql = "SELECT id, account_id, created_at FROM transaction_imports
                   WHERE user_id = $1 ORDER BY created_at, id";
        let imports: Vec<(Uuid, Uuid, Timestamp)> = rows(connection, user, sql).await?;
        let sql = "SELECT * FROM statements WHERE user_id = $1 ORDER BY created_at, id";
        let statements: Vec<StatementRow> = rows(connection, user, sql).await?;
        let sql = "SELECT settings FROM client_settings WHERE user_id = $1";
        let settings: Vec<(Json<Map<String, Value>>,)> = rows(connection, user, sql).await?;
        let mut query = QueryBuilder::new(ledger::SELECT);
        query
            .push_bind(user.uuid())
            .push(" ORDER BY created_at, id");
        let transactions: Vec<TransactionRow> = query
            .build_query_as()
            .fetch_all(&mut *connection)
            .await
            .map_err(failed(READ))?;
        let statements = statement_rows::with_files(connection, user, statements).await?;

        Ok(Books {
            accounts: accounts
                .into_iter()
                .map(|row| self.accounts.account(user, row))
                .collect::<DomainResult<_>>()?,
            categories: categories
                .into_iter()
                .map(|row| row.category(user))
                .collect(),
            tags: tags.into_iter().map(|row| row.tag(user)).collect(),
            rule_groups: groups.into_iter().map(|row| row.group(user)).collect(),
            rules: rules
                .into_iter()
                .map(|row| row.rule(user))
                .collect::<DomainResult<_>>()?,
            imports: imports
                .into_iter()
                .map(|(id, account_id, created_at)| TransactionImport {
                    id,
                    user_id: user,
                    account_id,
                    created_at: created_at.to_jiff(),
                })
                .collect(),
            transactions: transactions.into_iter().map(Transaction::from).collect(),
            statements,
            settings: settings
                .into_iter()
                .next()
                .map(|(Json(settings),)| settings),
        })
    }

    async fn has_records(&self, user: UserId) -> DomainResult<bool> {
        // The system accounts are not the owner's work.
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM accounts WHERE user_id = $1
                 AND account_type NOT IN ('unknown', 'revenue', 'expense', 'tumbler'))
               OR EXISTS (SELECT FROM categories WHERE user_id = $1)
               OR EXISTS (SELECT FROM tags WHERE user_id = $1)
               OR EXISTS (SELECT FROM rule_groups WHERE user_id = $1)",
        )
        .bind(user.uuid())
        .fetch_one(&self.pool)
        .await
        .map_err(failed(READ))
    }

    async fn replace(&self, user: UserId, books: &Books) -> DomainResult<Box<dyn Restoration>> {
        let mut transaction = self.pool.begin().await.map_err(failed(REPLACE))?;
        // Transactions, statements and jobs go with their accounts.
        for sql in [
            "DELETE FROM accounts WHERE user_id = $1",
            "DELETE FROM categories WHERE user_id = $1",
            "DELETE FROM tags WHERE user_id = $1",
            "DELETE FROM rule_groups WHERE user_id = $1",
            "DELETE FROM client_settings WHERE user_id = $1",
        ] {
            sqlx::query(sql)
                .bind(user.uuid())
                .execute(&mut *transaction)
                .await
                .map_err(failed(REPLACE))?;
        }
        for account in &books.accounts {
            let inserted = self.accounts.insert_into(&mut transaction, account).await?;
            inserted.map_err(refused)?;
        }
        insert_records(&mut transaction, user, books)
            .await
            .map_err(refused)?;
        Ok(Box::new(SqlxRestoration {
            transaction,
            statements: self.statements.clone(),
        }))
    }
}

async fn insert_records(
    connection: &mut PgConnection,
    user: UserId,
    books: &Books,
) -> sqlx::Result<()> {
    for category in &books.categories {
        taxonomy::insert_category(connection, category).await?;
    }
    for tag in &books.tags {
        taxonomy::insert_tag(&mut *connection, tag).await?;
    }
    for group in &books.rule_groups {
        rules::insert_group(&mut *connection, group).await?;
    }
    for rule in &books.rules {
        rules::insert_rule(&mut *connection, rule).await?;
    }
    for import in &books.imports {
        ledger::insert_import(connection, import).await?;
    }
    for transactions in books.transactions.chunks(BATCH) {
        ledger::insert(connection, transactions).await?;
    }
    for statement in &books.statements {
        statement_rows::write_statement(connection, statement_rows::INSERT, statement).await?;
    }
    if let Some(settings) = &books.settings {
        sqlx::query(
            "INSERT INTO client_settings (updated_at, user_id, settings) VALUES (now(), $1, $2)",
        )
        .bind(user.uuid())
        .bind(Json(settings))
        .execute(connection)
        .await?;
    }
    Ok(())
}

#[async_trait]
impl Restoration for SqlxRestoration {
    async fn add_file(
        &mut self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()> {
        self.statements
            .insert_file(&mut self.transaction, statement, format, content)
            .await?
            .map_err(refused)
    }

    async fn commit(self: Box<Self>) -> DomainResult<()> {
        self.transaction.commit().await.map_err(refused)
    }
}

/// The records came from a file, so what the database refuses is its fault.
fn refused(error: sqlx::Error) -> DomainError {
    let Some(database) = error.as_database_error() else {
        return DomainError::internal(REPLACE, error);
    };
    let constraint = database.constraint().unwrap_or_default();
    if constraint == "accounts_system_key" {
        // The app added its own accounts in the meantime.
        return stale();
    }
    if database.is_unique_violation() && constraint.ends_with("_pkey") {
        return DomainError::business_rule(
            "Someone else on this server has the records of this backup.",
            "RECORDS_TAKEN",
        );
    }
    // Class 22 is invalid data, and class 23 a constraint that does not hold.
    let code = database.code().unwrap_or_default();
    if code.starts_with("22") || code.starts_with("23") {
        return damaged();
    }
    DomainError::internal(REPLACE, error)
}
