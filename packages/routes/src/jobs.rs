//! Works off the background jobs. The queue is in the database, so what a restart cuts off runs
//! again. Only one server may run on a database at a time.

use std::future::{Future, pending};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use networthdb_core::domains::mail::entities::SyncJob;
use networthdb_core::domains::mail::services::SyncService;
use networthdb_core::{DomainError, DomainResult, UserId};
use tokio::sync::Notify;
use tokio::task::JoinSet;

const AT_ONCE: usize = 4;
/// How long to wait when the database does not answer.
const RETRY: Duration = Duration::from_secs(60);
const MAX_JOB_TIME: Duration = Duration::from_secs(5 * 60);
const OWNER_CHECK_INTERVAL: Duration = Duration::from_secs(5);

type OwnerCheck =
    dyn Fn(UserId) -> Pin<Box<dyn Future<Output = DomainResult<bool>> + Send>> + Send + Sync;

#[derive(Clone)]
pub struct JobRunner {
    service: SyncService,
    wake: Arc<Notify>,
    owner_check: Option<Arc<OwnerCheck>>,
}

impl JobRunner {
    pub fn new(service: SyncService) -> Self {
        Self {
            service,
            wake: Arc::new(Notify::new()),
            owner_check: None,
        }
    }

    pub fn with_owner_check<F, Fut>(mut self, check: F) -> Self
    where
        F: Fn(UserId) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = DomainResult<bool>> + Send + 'static,
    {
        self.owner_check = Some(Arc::new(move |user| Box::pin(check(user))));
        self
    }

    /// Tells the runner about a new job.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Runs until the process ends.
    pub async fn run(self) {
        let mut running = JoinSet::new();
        loop {
            let started = self.start_jobs(&mut running).await;
            if let Err(error) = &started {
                tracing::error!(error = %error, "api.jobs.claim.failed");
            }
            tokio::select! {
                () = self.wake.notified() => {}
                Some(ended) = running.join_next() => if let Err(error) = ended {
                    tracing::error!(error = %error, "api.jobs.run.crashed");
                },
                () = tokio::time::sleep(RETRY), if started.is_err() => {}
            }
        }
    }

    async fn start_jobs(&self, running: &mut JoinSet<()>) -> DomainResult<()> {
        if running.is_empty() {
            // Nothing runs here, so a job marked as running was cut off.
            self.service.resume().await?;
        }
        while running.len() < AT_ONCE {
            let Some(job) = self.service.claim().await? else {
                break;
            };
            let runner = self.clone();
            running.spawn(async move {
                let id = job.id;
                if let Err(error) = runner.run_job(job).await {
                    tracing::error!(job = %id, error = %error, "api.jobs.run.failed");
                }
            });
        }
        Ok(())
    }

    async fn run_job(&self, job: SyncJob) -> DomainResult<()> {
        let (user, id) = (job.user_id, job.id);
        if let Some(check) = &self.owner_check {
            let active = check_owner(check, user).await;
            if !matches!(active, Ok(true)) {
                self.service.cancel(user, id).await?;
                return active.map(|_| ());
            }
        }
        tokio::select! {
            biased;
            stopped = self.owner_stopped(user) => {
                self.service.cancel(user, id).await?;
                stopped
            }
            () = tokio::time::sleep(MAX_JOB_TIME) => self.service.time_out(user, id).await,
            finished = self.service.run(job) => finished,
        }
    }

    async fn owner_stopped(&self, user: UserId) -> DomainResult<()> {
        let Some(check) = &self.owner_check else {
            return pending().await;
        };
        loop {
            tokio::time::sleep(OWNER_CHECK_INTERVAL).await;
            if !check_owner(check, user).await? {
                return Ok(());
            }
        }
    }

    pub async fn purge(&self) {
        if let Err(error) = self.service.purge().await {
            tracing::warn!(error = %error, "api.jobs.purge.failed");
        }
    }
}

async fn check_owner(check: &Arc<OwnerCheck>, user: UserId) -> DomainResult<bool> {
    tokio::time::timeout(OWNER_CHECK_INTERVAL, check(user))
        .await
        .map_err(|error| DomainError::internal("api.jobs.owner.check.failed", error))?
}
