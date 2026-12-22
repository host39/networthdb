use std::sync::Arc;

use async_trait::async_trait;
use jiff_sqlx::{Timestamp, ToSqlx};
use networthdb_core::domains::mail::entities::{MailSource, SyncJob, SyncReport};
use networthdb_core::domains::mail::repositories::{MailSourceRepository, SyncJobRepository};
use networthdb_core::{DomainError, DomainResult, SecretBox, UserId};
use sqlx::FromRow;
use sqlx::types::Json;
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::{failed, seal_context, stale, unreadable};

const COLUMN: &str = "mail_sources.settings";

#[derive(Clone)]
pub struct SqlxMailSourceRepository {
    pool: DbPool,
    secrets: Arc<dyn SecretBox>,
}

#[derive(FromRow)]
struct SourceRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    id: Uuid,
    label: String,
    settings: Vec<u8>,
}

impl SqlxMailSourceRepository {
    pub fn new(pool: DbPool, secrets: Arc<dyn SecretBox>) -> Self {
        Self { pool, secrets }
    }

    fn source(&self, user: UserId, row: SourceRow) -> DomainResult<MailSource> {
        let context = seal_context(COLUMN, user, row.id);
        let settings = self.secrets.open(&row.settings, &context)?;
        Ok(MailSource {
            id: row.id,
            user_id: user,
            label: row.label,
            settings: serde_json::from_slice(&settings)
                .map_err(|error| DomainError::internal("database.sources.read.failed", error))?,
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        })
    }
}

#[async_trait]
impl MailSourceRepository for SqlxMailSourceRepository {
    async fn list(&self, user: UserId) -> DomainResult<Vec<MailSource>> {
        let rows: Vec<SourceRow> =
            sqlx::query_as("SELECT * FROM mail_sources WHERE user_id = $1 ORDER BY created_at, id")
                .bind(user.uuid())
                .fetch_all(&self.pool)
                .await
                .map_err(failed("database.sources.list.failed"))?;
        rows.into_iter().map(|row| self.source(user, row)).collect()
    }

    async fn save(&self, source: &MailSource) -> DomainResult<()> {
        let settings = serde_json::to_vec(&source.settings)
            .map_err(|error| DomainError::internal("database.sources.seal.failed", error))?;
        let context = seal_context(COLUMN, source.user_id, source.id);
        let saved = sqlx::query(
            "INSERT INTO mail_sources (created_at, updated_at, id, user_id, label, settings)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET updated_at = $2, label = $5, settings = $6
             WHERE mail_sources.user_id = $4",
        )
        .bind(source.created_at.to_sqlx())
        .bind(source.updated_at.to_sqlx())
        .bind(source.id)
        .bind(source.user_id.uuid())
        .bind(&source.label)
        .bind(self.secrets.seal(&settings, &context)?)
        .execute(&self.pool)
        .await
        .map_err(failed("database.sources.save.failed"))?;
        if saved.rows_affected() == 0 {
            return Err(stale());
        }
        Ok(())
    }

    async fn delete(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM mail_sources WHERE user_id = $1 AND id = $2")
            .bind(user.uuid())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(failed("database.sources.delete.failed"))?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlxSyncJobRepository {
    pool: DbPool,
}

#[derive(FromRow)]
struct JobRow {
    created_at: Timestamp,
    finished_at: Option<Timestamp>,
    id: Uuid,
    user_id: Uuid,
    account_id: Uuid,
    attempts: i32,
    status: String,
    error: Option<String>,
    report: Json<SyncReport>,
}

impl TryFrom<JobRow> for SyncJob {
    type Error = DomainError;

    fn try_from(row: JobRow) -> DomainResult<Self> {
        Ok(Self {
            id: row.id,
            user_id: UserId::new(row.user_id),
            account_id: row.account_id,
            status: row
                .status
                .parse()
                .map_err(|value| unreadable("database.jobs.read.failed", value))?,
            report: row.report.0,
            error: row.error,
            attempts: row.attempts.unsigned_abs(),
            created_at: row.created_at.to_jiff(),
            finished_at: row.finished_at.map(Timestamp::to_jiff),
        })
    }
}

impl SqlxSyncJobRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SyncJobRepository for SqlxSyncJobRepository {
    async fn list(&self, user: UserId, limit: i64) -> DomainResult<Vec<SyncJob>> {
        let rows: Vec<JobRow> = sqlx::query_as(
            "SELECT * FROM sync_jobs WHERE user_id = $1 ORDER BY created_at DESC, id DESC LIMIT $2",
        )
        .bind(user.uuid())
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.jobs.list.failed"))?;
        rows.into_iter().map(SyncJob::try_from).collect()
    }

    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Option<SyncJob>> {
        let row: Option<JobRow> =
            sqlx::query_as("SELECT * FROM sync_jobs WHERE user_id = $1 AND id = $2")
                .bind(user.uuid())
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(failed("database.jobs.get.failed"))?;
        row.map(SyncJob::try_from).transpose()
    }

    async fn last_completed(&self, user: UserId, account: Uuid) -> DomainResult<Option<SyncJob>> {
        let row: Option<JobRow> = sqlx::query_as(
            "SELECT * FROM sync_jobs WHERE user_id = $1 AND account_id = $2 AND status = 'completed'
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(user.uuid())
        .bind(account)
        .fetch_optional(&self.pool)
        .await
        .map_err(failed("database.jobs.last.failed"))?;
        row.map(SyncJob::try_from).transpose()
    }

    async fn insert(&self, job: &SyncJob) -> DomainResult<()> {
        let inserted = sqlx::query(
            "INSERT INTO sync_jobs (created_at, finished_at, id, user_id, account_id, attempts,
               status, error, report)
             VALUES ($1, $2, $3, $4, $5, 0, $6, $7, $8)
             ON CONFLICT (user_id, account_id) WHERE status IN ('queued', 'running') DO NOTHING",
        )
        .bind(job.created_at.to_sqlx())
        .bind(job.finished_at.map(ToSqlx::to_sqlx))
        .bind(job.id)
        .bind(job.user_id.uuid())
        .bind(job.account_id)
        .bind(job.status.as_str())
        .bind(&job.error)
        .bind(Json(&job.report))
        .execute(&self.pool)
        .await
        .map_err(failed("database.jobs.insert.failed"))?;
        if inserted.rows_affected() == 0 {
            return Err(SyncJob::is_running());
        }
        Ok(())
    }

    async fn claim(&self) -> DomainResult<Option<SyncJob>> {
        let row: Option<JobRow> = sqlx::query_as(
            "UPDATE sync_jobs SET status = 'running', attempts = attempts + 1
             WHERE id = (
               SELECT id FROM sync_jobs AS queued
               WHERE status = 'queued' AND NOT EXISTS (
                 SELECT FROM sync_jobs AS running
                 WHERE running.user_id = queued.user_id AND running.status = 'running'
               )
               ORDER BY created_at, id LIMIT 1 FOR UPDATE
             )
             RETURNING *",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(failed("database.jobs.claim.failed"))?;
        row.map(SyncJob::try_from).transpose()
    }

    async fn progress(&self, id: Uuid, report: &SyncReport) -> DomainResult<bool> {
        let saved =
            sqlx::query("UPDATE sync_jobs SET report = $2 WHERE id = $1 AND status = 'running'")
                .bind(id)
                .bind(Json(report))
                .execute(&self.pool)
                .await
                .map_err(failed("database.jobs.progress.failed"))?;
        Ok(saved.rows_affected() > 0)
    }

    async fn finish(&self, job: &SyncJob) -> DomainResult<()> {
        sqlx::query(
            "UPDATE sync_jobs SET finished_at = $2, status = $3, error = $4, report = $5
             WHERE id = $1 AND status = 'running'",
        )
        .bind(job.id)
        .bind(job.finished_at.map(ToSqlx::to_sqlx))
        .bind(job.status.as_str())
        .bind(&job.error)
        .bind(Json(&job.report))
        .execute(&self.pool)
        .await
        .map_err(failed("database.jobs.finish.failed"))?;
        Ok(())
    }

    async fn cancel(&self, user: UserId, id: Uuid, now: jiff::Timestamp) -> DomainResult<()> {
        sqlx::query(
            "UPDATE sync_jobs SET finished_at = $3, status = 'cancelled'
             WHERE user_id = $1 AND id = $2 AND status IN ('queued', 'running')",
        )
        .bind(user.uuid())
        .bind(id)
        .bind(now.to_sqlx())
        .execute(&self.pool)
        .await
        .map_err(failed("database.jobs.cancel.failed"))?;
        Ok(())
    }

    async fn requeue(&self) -> DomainResult<u64> {
        let requeued =
            sqlx::query("UPDATE sync_jobs SET status = 'queued' WHERE status = 'running'")
                .execute(&self.pool)
                .await
                .map_err(failed("database.jobs.requeue.failed"))?;
        Ok(requeued.rows_affected())
    }

    async fn purge(&self, limit: jiff::Timestamp) -> DomainResult<u64> {
        let purged = sqlx::query("DELETE FROM sync_jobs WHERE finished_at < $1")
            .bind(limit.to_sqlx())
            .execute(&self.pool)
            .await
            .map_err(failed("database.jobs.purge.failed"))?;
        Ok(purged.rows_affected())
    }
}
