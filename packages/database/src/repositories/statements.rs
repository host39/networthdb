use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use jiff_sqlx::{Date, Timestamp, ToSqlx};
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::statements::entities::{
    FileFormat, MailedStatement, Statement, StatementFileInfo,
};
use networthdb_core::domains::statements::repositories::{
    MAIL_QUEUE_BYTES, MAIL_QUEUE_FILES, StatementChange, StatementRepository, mail_queue_full,
};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, DomainResult, SecretBox, UserId};
use sqlx::{FromRow, PgConnection, types::Json};
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::{failed, ledger, seal_context, stale, unreadable};

#[derive(Clone)]
pub struct SqlxStatementRepository {
    pool: DbPool,
    secrets: Arc<dyn SecretBox>,
}

#[derive(FromRow)]
pub(super) struct StatementRow {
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
    annual_months: Option<Json<Vec<jiff::civil::Date>>>,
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
            annual_months: self.annual_months.map(|months| months.0),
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

    pub(super) async fn insert_file(
        &self,
        connection: &mut PgConnection,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<sqlx::Result<()>> {
        let user = statement.user_id;
        let context = context(user, statement.id, format);
        let sealed = self.secrets.seal(content, &context)?;
        let inserted = sqlx::query(
            "INSERT INTO statement_files (size, user_id, statement_id, format, content)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(i64::try_from(content.len()).unwrap_or(i64::MAX))
        .bind(user.uuid())
        .bind(statement.id)
        .bind(format.as_str())
        .bind(sealed)
        .execute(connection)
        .await;
        Ok(inserted.map(|_| ()))
    }

    fn unseal_mail(&self, user: UserId, id: Uuid, sealed: &[u8]) -> DomainResult<MailedStatement> {
        let context = seal_context("statement_mail.info", user, id);
        let info = self.secrets.open(sealed, &context)?;
        serde_json::from_slice(&info)
            .map_err(|error| DomainError::internal("database.statements.mail.read.failed", error))
    }

    async fn save_file(
        &self,
        connection: &mut PgConnection,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()> {
        let key = "database.statements.add-file.failed";
        write_statement(connection, SAVE, statement)
            .await
            .map_err(file_failed(key))?;
        self.insert_file(connection, statement, format, content)
            .await?
            .map_err(file_failed(key))
    }
}

/// Adds what is known about the files of each statement.
pub(super) async fn with_files(
    connection: &mut PgConnection,
    user: UserId,
    rows: Vec<StatementRow>,
) -> DomainResult<Vec<Statement>> {
    let key = "database.statements.list-files.failed";
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let found: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT statement_id, format, size FROM statement_files
         WHERE statement_id = ANY($1) ORDER BY format",
    )
    .bind(ids)
    .fetch_all(connection)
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

macro_rules! insert_statement {
    ($conflict:literal) => {
        concat!(
            "INSERT INTO statements (created_at, opening_balance, closing_balance, period_start,
               period_end, id, user_id, account_id, import_id, approximate, transactions_synced,
               period, annual_months)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) ",
            $conflict
        )
    };
}

pub(super) const INSERT: &str = insert_statement!("");
/// Changes what a new file can say about a statement that is there.
const SAVE: &str = insert_statement!(
    "ON CONFLICT (id) DO UPDATE SET opening_balance = $2, closing_balance = $3,
       period_start = $4, period_end = $5, approximate = $10, annual_months = $13"
);

pub(super) async fn write_statement(
    connection: &mut PgConnection,
    sql: &'static str,
    statement: &Statement,
) -> sqlx::Result<()> {
    sqlx::query(sql)
        .bind(statement.created_at.to_sqlx())
        .bind(statement.opening_balance)
        .bind(statement.closing_balance)
        .bind(statement.range.from.to_sqlx())
        .bind(statement.range.to.to_sqlx())
        .bind(statement.id)
        .bind(statement.user_id.uuid())
        .bind(statement.account_id)
        .bind(statement.import_id)
        .bind(statement.approximate)
        .bind(statement.transactions_synced)
        .bind(statement.period.to_string())
        .bind(statement.annual_months.as_ref().map(Json))
        .execute(connection)
        .await?;
    Ok(())
}

fn context(user: UserId, statement: Uuid, format: FileFormat) -> String {
    let column = format!("statement_files.content.{format}");
    seal_context(&column, user, statement)
}

async fn lock_account(
    connection: &mut PgConnection,
    user: UserId,
    account: Uuid,
) -> DomainResult<Timestamp> {
    sqlx::query_scalar(
        "SELECT updated_at FROM accounts WHERE user_id = $1 AND id = $2 FOR NO KEY UPDATE",
    )
    .bind(user.uuid())
    .bind(account)
    .fetch_optional(connection)
    .await
    .map_err(failed("database.statements.lock-account.failed"))?
    .ok_or_else(stale)
}

async fn list(
    connection: &mut PgConnection,
    user: UserId,
    account: Uuid,
    lock: bool,
) -> DomainResult<Vec<Statement>> {
    let sql = if lock {
        "SELECT * FROM statements WHERE user_id = $1 AND account_id = $2
         ORDER BY period_start, period FOR UPDATE"
    } else {
        "SELECT * FROM statements WHERE user_id = $1 AND account_id = $2
         ORDER BY period_start, period"
    };
    let rows: Vec<StatementRow> = sqlx::query_as(sql)
        .bind(user.uuid())
        .bind(account)
        .fetch_all(&mut *connection)
        .await
        .map_err(failed("database.statements.list.failed"))?;
    with_files(connection, user, rows).await
}

const REMOVE_MAIL: &str =
    "DELETE FROM statement_mail WHERE user_id = $1 AND account_id = $2 AND id = $3";

#[async_trait]
impl StatementRepository for SqlxStatementRepository {
    async fn list(&self, user: UserId, account: Uuid) -> DomainResult<Vec<Statement>> {
        let key = "database.statements.list.failed";
        let mut connection = self.pool.acquire().await.map_err(failed(key))?;
        list(&mut connection, user, account, false).await
    }

    async fn add_file(
        &self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()> {
        let key = "database.statements.add-file.failed";
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        lock_account(&mut transaction, statement.user_id, statement.account_id).await?;
        self.save_file(&mut transaction, statement, format, content)
            .await?;
        transaction.commit().await.map_err(failed(key))
    }

    async fn apply(&self, account: &Account, change: StatementChange) -> DomainResult<()> {
        let key = "database.statements.apply.failed";
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        let user = account.user_id;
        if lock_account(&mut transaction, user, account.id)
            .await?
            .to_jiff()
            != account.updated_at
            || list(&mut transaction, user, account.id, true).await? != change.before
        {
            return Err(stale());
        }
        if let Some(id) = change.approve {
            let removed = sqlx::query(REMOVE_MAIL)
                .bind(user.uuid())
                .bind(account.id)
                .bind(id)
                .execute(&mut *transaction)
                .await
                .map_err(failed(key))?;
            if removed.rows_affected() != 1 {
                return Err(DomainError::not_found("MailedStatement", id.to_string()));
            }
        }
        for file in change.files {
            self.save_file(
                &mut transaction,
                &file.statement,
                file.format,
                &file.content,
            )
            .await?;
        }
        for statement in change.metadata {
            sqlx::query(
                "UPDATE statements SET period_start = $4, period_end = $5, approximate = $6,
                   annual_months = $7, opening_balance = $8, closing_balance = $9
                 WHERE user_id = $1 AND account_id = $2 AND id = $3",
            )
            .bind(user.uuid())
            .bind(account.id)
            .bind(statement.id)
            .bind(statement.range.from.to_sqlx())
            .bind(statement.range.to.to_sqlx())
            .bind(statement.approximate)
            .bind(statement.annual_months.map(Json))
            .bind(statement.opening_balance)
            .bind(statement.closing_balance)
            .execute(&mut *transaction)
            .await
            .map_err(failed(key))?;
        }
        if let Some((id, format)) = change.remove_file {
            sqlx::query("DELETE FROM statement_files WHERE user_id = $1 AND statement_id = $2 AND format = $3")
                .bind(user.uuid())
                .bind(id)
                .bind(format.as_str())
                .execute(&mut *transaction)
                .await
                .map_err(failed(key))?;
        }
        for change in &change.ledger {
            ledger::apply(&mut transaction, user, change).await?;
        }
        if let Some(id) = change.remove {
            sqlx::query(
                "DELETE FROM statements WHERE user_id = $1 AND account_id = $2 AND id = $3",
            )
            .bind(user.uuid())
            .bind(account.id)
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(failed(key))?;
        }
        transaction.commit().await.map_err(failed(key))
    }

    async fn stage_mail(
        &self,
        user: UserId,
        account: Uuid,
        mail: MailedStatement,
        digest: [u8; 32],
        content: Vec<u8>,
    ) -> DomainResult<bool> {
        let key = "database.statements.mail.stage.failed";
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        lock_account(&mut transaction, user, account).await?;
        let (known, count, bytes): (bool, i64, i64) = sqlx::query_as(
            "SELECT coalesce(bool_or(digest = $3), false), count(*), coalesce(sum(size), 0)::bigint
             FROM statement_mail WHERE user_id = $1 AND account_id = $2",
        )
        .bind(user.uuid())
        .bind(account)
        .bind(digest.as_slice())
        .fetch_one(&mut *transaction)
        .await
        .map_err(failed(key))?;
        if known {
            return Ok(false);
        }
        let size = i64::try_from(content.len()).unwrap_or(i64::MAX);
        if count >= MAIL_QUEUE_FILES || bytes.saturating_add(size) > MAIL_QUEUE_BYTES {
            return Err(mail_queue_full());
        }
        let info = serde_json::to_vec(&mail).map_err(|error| DomainError::internal(key, error))?;
        let info = self
            .secrets
            .seal(&info, &seal_context("statement_mail.info", user, mail.id))?;
        let content = self.secrets.seal(
            &content,
            &seal_context("statement_mail.content", user, mail.id),
        )?;
        sqlx::query(
            "INSERT INTO statement_mail (size, id, user_id, account_id, digest, info, content)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(size)
        .bind(mail.id)
        .bind(user.uuid())
        .bind(account)
        .bind(digest.as_slice())
        .bind(info)
        .bind(content)
        .execute(&mut *transaction)
        .await
        .map_err(failed(key))?;
        transaction.commit().await.map_err(failed(key))?;
        Ok(true)
    }

    async fn pending_mail(
        &self,
        user: UserId,
        account: Uuid,
    ) -> DomainResult<Vec<MailedStatement>> {
        let rows: Vec<(Uuid, Vec<u8>)> = sqlx::query_as(
            "SELECT id, info FROM statement_mail WHERE user_id = $1 AND account_id = $2 ORDER BY id DESC",
        )
        .bind(user.uuid())
        .bind(account)
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.statements.mail.list.failed"))?;
        rows.into_iter()
            .map(|(id, info)| self.unseal_mail(user, id, &info))
            .collect()
    }

    async fn mailed_file(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
    ) -> DomainResult<Option<(MailedStatement, Vec<u8>)>> {
        let row: Option<(Vec<u8>, Vec<u8>)> = sqlx::query_as(
            "SELECT info, content FROM statement_mail WHERE user_id = $1 AND account_id = $2 AND id = $3",
        )
        .bind(user.uuid())
        .bind(account)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(failed("database.statements.mail.get.failed"))?;
        row.map(|(info, content)| {
            let info = self.unseal_mail(user, id, &info)?;
            let content = self
                .secrets
                .open(&content, &seal_context("statement_mail.content", user, id))?;
            Ok((info, content))
        })
        .transpose()
    }

    async fn discard_mail(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<bool> {
        let removed = sqlx::query(REMOVE_MAIL)
            .bind(user.uuid())
            .bind(account)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(failed("database.statements.mail.discard.failed"))?;
        Ok(removed.rows_affected() == 1)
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
        Some(database) if database.is_unique_violation() => StatementFileInfo::exists(),
        _ => failed(key)(error),
    }
}
