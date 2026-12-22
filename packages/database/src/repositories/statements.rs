use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use jiff_sqlx::{Date, Timestamp, ToSqlx};
use networthdb_core::domains::statements::entities::{FileFormat, Statement, StatementFileInfo};
use networthdb_core::domains::statements::repositories::StatementRepository;
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, DomainResult, SecretBox, UserId};
use sqlx::FromRow;
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::{failed, seal_context, unreadable};

#[derive(Clone)]
pub struct SqlxStatementRepository {
    pool: DbPool,
    secrets: Arc<dyn SecretBox>,
}

#[derive(FromRow)]
struct StatementRow {
    created_at: Timestamp,
    opening_balance: Option<i64>,
    closing_balance: Option<i64>,
    period_start: Date,
    period_end: Date,
    id: Uuid,
    account_id: Uuid,
    import_id: Option<Uuid>,
    approximate: bool,
    transactions_synced: bool,
    period: String,
}

impl StatementRow {
    fn statement(self, user: UserId, files: Vec<StatementFileInfo>) -> DomainResult<Statement> {
        Ok(Statement {
            id: self.id,
            user_id: user,
            account_id: self.account_id,
            period: self
                .period
                .parse()
                .map_err(|value| unreadable("database.statements.read.failed", value))?,
            range: DateRange {
                from: self.period_start.to_jiff(),
                to: self.period_end.to_jiff(),
            },
            approximate: self.approximate,
            opening_balance: self.opening_balance,
            closing_balance: self.closing_balance,
            transactions_synced: self.transactions_synced,
            import_id: self.import_id,
            files,
            created_at: self.created_at.to_jiff(),
        })
    }
}

impl SqlxStatementRepository {
    pub fn new(pool: DbPool, secrets: Arc<dyn SecretBox>) -> Self {
        Self { pool, secrets }
    }
}

fn context(user: UserId, statement: Uuid, format: FileFormat) -> String {
    let column = format!("statement_files.content.{format}");
    seal_context(&column, user, statement)
}

#[async_trait]
impl StatementRepository for SqlxStatementRepository {
    async fn list(&self, user: UserId, account: Uuid) -> DomainResult<Vec<Statement>> {
        let key = "database.statements.list.failed";
        let rows: Vec<StatementRow> = sqlx::query_as(
            "SELECT * FROM statements WHERE user_id = $1 AND account_id = $2
             ORDER BY period_start, period",
        )
        .bind(user.uuid())
        .bind(account)
        .fetch_all(&self.pool)
        .await
        .map_err(failed(key))?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let found: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT statement_id, format, size FROM statement_files
             WHERE statement_id = ANY($1) ORDER BY format",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await
        .map_err(failed(key))?;
        let mut files: HashMap<Uuid, Vec<StatementFileInfo>> = HashMap::new();
        for (statement, format, size) in found {
            files.entry(statement).or_default().push(StatementFileInfo {
                format: format.parse().map_err(|value| unreadable(key, value))?,
                size: size.unsigned_abs(),
            });
        }
        rows.into_iter()
            .map(|row| {
                let files = files.remove(&row.id).unwrap_or_default();
                row.statement(user, files)
            })
            .collect()
    }

    async fn add_file(
        &self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()> {
        let key = "database.statements.add-file.failed";
        let user = statement.user_id;
        let sealed = self
            .secrets
            .seal(content, &context(user, statement.id, format))?;
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        sqlx::query(
            "INSERT INTO statements (created_at, opening_balance, closing_balance, period_start,
               period_end, id, user_id, account_id, import_id, approximate, transactions_synced,
               period)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (id) DO UPDATE SET opening_balance = $2, closing_balance = $3",
        )
        .bind(statement.created_at.to_sqlx())
        .bind(statement.opening_balance)
        .bind(statement.closing_balance)
        .bind(statement.range.from.to_sqlx())
        .bind(statement.range.to.to_sqlx())
        .bind(statement.id)
        .bind(user.uuid())
        .bind(statement.account_id)
        .bind(statement.import_id)
        .bind(statement.approximate)
        .bind(statement.transactions_synced)
        .bind(statement.period.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(file_failed(key))?;
        sqlx::query(
            "INSERT INTO statement_files (size, user_id, statement_id, format, content)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(i64::try_from(content.len()).unwrap_or(i64::MAX))
        .bind(user.uuid())
        .bind(statement.id)
        .bind(format.as_str())
        .bind(sealed)
        .execute(&mut *transaction)
        .await
        .map_err(file_failed(key))?;
        transaction.commit().await.map_err(failed(key))
    }

    async fn file(
        &self,
        user: UserId,
        statement: Uuid,
        format: FileFormat,
    ) -> DomainResult<Option<Vec<u8>>> {
        let sealed: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT content FROM statement_files
             WHERE user_id = $1 AND statement_id = $2 AND format = $3",
        )
        .bind(user.uuid())
        .bind(statement)
        .bind(format.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(failed("database.statements.file.failed"))?;
        sealed
            .map(|sealed| {
                self.secrets
                    .open(&sealed, &context(user, statement, format))
            })
            .transpose()
    }
}

fn file_failed(key: &'static str) -> impl Fn(sqlx::Error) -> DomainError {
    move |error| match error.as_database_error() {
        Some(database) if database.is_unique_violation() => DomainError::business_rule(
            "A file already exists for that period.",
            "STATEMENT_FILE_EXISTS",
        ),
        _ => failed(key)(error),
    }
}
