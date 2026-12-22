//! Works off the background jobs. The queue is in the database, so what a restart cuts off runs
//! again. Only one server may run on a database at a time.

use std::sync::Arc;
use std::time::Duration;

use networthdb_core::DomainResult;
use networthdb_core::domains::mail::services::SyncService;
use tokio::sync::Notify;
use tokio::task::JoinSet;

const AT_ONCE: usize = 4;
/// How long to wait when the database does not answer.
const RETRY: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct JobRunner {
    service: SyncService,
    wake: Arc<Notify>,
}

impl JobRunner {
    pub fn new(service: SyncService) -> Self {
        Self {
            service,
            wake: Arc::new(Notify::new()),
        }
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
            let service = self.service.clone();
            running.spawn(async move {
                let id = job.id;
                if let Err(error) = service.run(job).await {
                    tracing::error!(job = %id, error = %error, "api.jobs.run.failed");
                }
            });
        }
        Ok(())
    }

    pub async fn purge(&self) {
        if let Err(error) = self.service.purge().await {
            tracing::warn!(error = %error, "api.jobs.purge.failed");
        }
    }
}
