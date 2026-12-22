use async_trait::async_trait;
use jiff::Timestamp;
use networthdb_core::domains::mail::entities::{JobStatus, SyncJob, SyncReport};
use networthdb_core::domains::mail::repositories::SyncJobRepository;
use networthdb_core::{DomainResult, UserId};
use rusqlite::{Connection, params};
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::{StoreResult, stale};
use crate::store::records::{self, Kind};

/// The newest first.
fn all(connection: &Connection, user: UserId) -> StoreResult<Vec<SyncJob>> {
    let mut query = connection.prepare_cached("SELECT value FROM jobs")?;
    let values = query.query_map([], |row| row.get::<_, String>(0))?;
    let mut jobs = Vec::new();
    for value in values {
        let mut job: SyncJob = serde_json::from_str(&value?)?;
        job.user_id = user;
        jobs.push(job);
    }
    jobs.sort_by_key(|job| std::cmp::Reverse((job.created_at, job.id)));
    Ok(jobs)
}

fn put(connection: &Connection, job: &SyncJob) -> StoreResult<()> {
    connection
        .prepare_cached(
            "INSERT INTO jobs (id, value) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
        )?
        .execute(params![job.id, serde_json::to_string(job)?])?;
    Ok(())
}

fn delete(connection: &Connection, id: Uuid) -> StoreResult<()> {
    connection
        .prepare_cached("DELETE FROM jobs WHERE id = ?")?
        .execute([id])?;
    Ok(())
}

pub fn delete_of_account(connection: &Connection, account: Uuid) -> StoreResult<()> {
    for job in all(connection, UserId::new(Uuid::nil()))? {
        if job.account_id == account {
            delete(connection, job.id)?;
        }
    }
    Ok(())
}

impl Store {
    async fn jobs<T: Send + 'static>(
        &self,
        user: UserId,
        pick: impl FnOnce(Vec<SyncJob>) -> T + Send + 'static,
    ) -> DomainResult<T> {
        self.read("store.jobs.read.failed", move |connection| {
            Ok(pick(all(connection, user)?))
        })
        .await
    }

    /// Changes the jobs that `change` takes, and returns how many those are.
    async fn change_jobs(
        &self,
        mut change: impl FnMut(&mut SyncJob) -> bool + Send + 'static,
    ) -> DomainResult<u64> {
        let user = self.user;
        self.write_quietly("store.jobs.change.failed", move |connection| {
            let mut changed = 0;
            for mut job in all(connection, user)? {
                if change(&mut job) {
                    put(connection, &job)?;
                    changed += 1;
                }
            }
            Ok(changed)
        })
        .await
    }
}

#[async_trait]
impl SyncJobRepository for Store {
    async fn list(&self, user: UserId, limit: i64) -> DomainResult<Vec<SyncJob>> {
        let limit = usize::try_from(limit).unwrap_or(0);
        self.jobs(user, move |jobs| jobs.into_iter().take(limit).collect())
            .await
    }

    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Option<SyncJob>> {
        self.jobs(user, move |jobs| jobs.into_iter().find(|job| job.id == id))
            .await
    }

    async fn last_completed(&self, user: UserId, account: Uuid) -> DomainResult<Option<SyncJob>> {
        self.jobs(user, move |jobs| {
            jobs.into_iter()
                .find(|job| job.account_id == account && job.status == JobStatus::Completed)
        })
        .await
    }

    async fn insert(&self, job: &SyncJob) -> DomainResult<()> {
        let job = job.clone();
        self.write_quietly("store.jobs.insert.failed", move |connection| {
            records::find(connection, Kind::Account, job.account_id)?.ok_or_else(stale)?;
            let jobs = all(connection, job.user_id)?;
            let is_active =
                |other: &SyncJob| other.account_id == job.account_id && other.status.is_active();
            if jobs.iter().any(is_active) {
                return Err(SyncJob::is_running().into());
            }
            put(connection, &job)
        })
        .await
    }

    async fn claim(&self) -> DomainResult<Option<SyncJob>> {
        let user = self.user;
        self.write_quietly("store.jobs.claim.failed", move |connection| {
            let jobs = all(connection, user)?;
            if jobs.iter().any(|job| job.status == JobStatus::Running) {
                return Ok(None);
            }
            let is_queued = |job: &SyncJob| job.status == JobStatus::Queued;
            let Some(mut job) = jobs.into_iter().rev().find(is_queued) else {
                return Ok(None);
            };
            job.status = JobStatus::Running;
            job.attempts += 1;
            put(connection, &job)?;
            Ok(Some(job))
        })
        .await
    }

    async fn progress(&self, id: Uuid, report: &SyncReport) -> DomainResult<bool> {
        let report = report.clone();
        let changed = self.change_jobs(move |job| {
            let is_it = job.id == id && job.status == JobStatus::Running;
            if is_it {
                job.report = report.clone();
            }
            is_it
        });
        Ok(changed.await? > 0)
    }

    async fn finish(&self, job: &SyncJob) -> DomainResult<()> {
        let end = job.clone();
        self.change_jobs(move |job| {
            let is_it = job.id == end.id && job.status == JobStatus::Running;
            if is_it {
                *job = SyncJob {
                    attempts: job.attempts,
                    ..end.clone()
                };
            }
            is_it
        })
        .await?;
        Ok(())
    }

    async fn cancel(&self, _: UserId, id: Uuid, now: Timestamp) -> DomainResult<()> {
        self.change_jobs(move |job| {
            let is_it = job.id == id && job.status.is_active();
            if is_it {
                job.status = JobStatus::Cancelled;
                job.finished_at = Some(now);
            }
            is_it
        })
        .await?;
        Ok(())
    }

    async fn requeue(&self) -> DomainResult<u64> {
        self.change_jobs(|job| {
            let is_running = job.status == JobStatus::Running;
            if is_running {
                job.status = JobStatus::Queued;
            }
            is_running
        })
        .await
    }

    async fn purge(&self, limit: Timestamp) -> DomainResult<u64> {
        let user = self.user;
        self.write_quietly("store.jobs.purge.failed", move |connection| {
            let jobs = all(connection, user)?.into_iter();
            let mut purged = 0;
            for job in jobs.filter(|job| job.finished_at.is_some_and(|end| end < limit)) {
                delete(connection, job.id)?;
                purged += 1;
            }
            Ok(purged)
        })
        .await
    }
}
