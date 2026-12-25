use std::sync::Arc;

use jiff::{Timestamp, ToSpan};
use uuid::Uuid;

use crate::domains::accounts::entities::Account;
use crate::domains::accounts::services::AccountService;
use crate::domains::mail::entities::{MailSource, SourceDraft, SyncJob, SyncReport};
use crate::domains::mail::matching::MailQuery;
use crate::domains::mail::repositories::{MailSourceRepository, SyncJobRepository};
use crate::domains::statements::services::StatementService;
use crate::ports::clock::Clock;
use crate::ports::mail_reader::{MailReader, Message};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

const MAX_SOURCES: usize = 20;
const LISTED_JOBS: i64 = 50;
/// How long finished jobs are kept, in hours: 90 days.
const KEPT_HOURS: i64 = 90 * 24;

/// Where the mail of each owner is.
#[derive(Clone)]
pub struct MailSourceService {
    sources: Arc<dyn MailSourceRepository>,
    reader: Arc<dyn MailReader>,
    clock: Arc<dyn Clock>,
}

impl MailSourceService {
    pub fn new(
        sources: Arc<dyn MailSourceRepository>,
        reader: Arc<dyn MailReader>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            sources,
            reader,
            clock,
        }
    }

    pub async fn list(&self, user: UserId) -> DomainResult<Vec<MailSource>> {
        self.sources.list(user).await
    }

    pub async fn create(&self, user: UserId, draft: SourceDraft) -> DomainResult<MailSource> {
        if self.sources.list(user).await?.len() >= MAX_SOURCES {
            return Err(DomainError::validation("There are too many sources.")
                .with_context("max", MAX_SOURCES));
        }
        self.save(MailSource::new(user, draft, self.clock.now())?)
            .await
    }

    pub async fn update(
        &self,
        user: UserId,
        id: Uuid,
        draft: SourceDraft,
    ) -> DomainResult<MailSource> {
        let source = self.get(user, id).await?;
        self.save(source.updated(draft, self.clock.now())?).await
    }

    pub async fn delete(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        self.get(user, id).await?;
        self.sources.delete(user, id).await
    }

    async fn get(&self, user: UserId, id: Uuid) -> DomainResult<MailSource> {
        let sources = self.sources.list(user).await?;
        sources
            .into_iter()
            .find(|source| source.id == id)
            .ok_or_else(|| DomainError::not_found("Source", id.to_string()))
    }

    async fn save(&self, source: MailSource) -> DomainResult<MailSource> {
        self.reader.check(&source.settings).await?;
        self.sources.save(&source).await?;
        Ok(source)
    }
}

/// Brings statements from mail into the accounts. A job is a row in the database, so it survives a
/// restart; [`SyncService::claim`] and [`SyncService::run`] work them off.
#[derive(Clone)]
pub struct SyncService {
    jobs: Arc<dyn SyncJobRepository>,
    sources: MailSourceService,
    accounts: AccountService,
    statements: StatementService,
    clock: Arc<dyn Clock>,
}

/// Why a sync stopped early.
enum Stop {
    Cancelled,
    Failed(DomainError),
}

impl From<DomainError> for Stop {
    fn from(error: DomainError) -> Self {
        Self::Failed(error)
    }
}

impl SyncService {
    pub fn new(
        jobs: Arc<dyn SyncJobRepository>,
        sources: MailSourceService,
        accounts: AccountService,
        statements: StatementService,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            jobs,
            sources,
            accounts,
            statements,
            clock,
        }
    }

    /// Queues a sync of the account.
    pub async fn start(&self, user: UserId, account: Uuid) -> DomainResult<SyncJob> {
        let account = self.accounts.get(user, account).await?;
        account.check_has_statements()?;
        if self.sources.list(user).await?.is_empty() {
            return Err(DomainError::validation("Add a mail source first."));
        }
        let query = MailQuery::new(&account, self.statements.mail_rules(&account), None);
        if query.rules.subjects.is_empty() {
            let message = "Enter the subjects of this account's statement mails first.";
            return Err(DomainError::validation(message).with_field("mail"));
        }
        if query.rules.from_addresses.is_empty() {
            let message = "Enter the senders of this account's statement mails first.";
            return Err(DomainError::validation(message).with_field("mail"));
        }
        let job = SyncJob::new(user, account.id, self.clock.now());
        self.jobs.insert(&job).await?;
        Ok(job)
    }

    /// The newest jobs of the owner.
    pub async fn jobs(&self, user: UserId) -> DomainResult<Vec<SyncJob>> {
        self.jobs.list(user, LISTED_JOBS).await
    }

    pub async fn job(&self, user: UserId, id: Uuid) -> DomainResult<SyncJob> {
        self.jobs
            .get(user, id)
            .await?
            .ok_or_else(|| DomainError::not_found("Job", id.to_string()))
    }

    /// Stops the job. What it stored stays.
    pub async fn cancel(&self, user: UserId, id: Uuid) -> DomainResult<SyncJob> {
        self.job(user, id).await?;
        self.jobs.cancel(user, id, self.clock.now()).await?;
        self.job(user, id).await
    }

    /// Queues what a restart cut off.
    pub async fn resume(&self) -> DomainResult<u64> {
        self.jobs.requeue().await
    }

    pub async fn purge(&self) -> DomainResult<u64> {
        let limit = self.clock.now().saturating_sub(KEPT_HOURS.hours());
        self.jobs
            .purge(limit.unwrap_or(Timestamp::UNIX_EPOCH))
            .await
    }

    pub async fn claim(&self) -> DomainResult<Option<SyncJob>> {
        self.jobs.claim().await
    }

    pub async fn time_out(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        let mut job = self.job(user, id).await?;
        let message = "Reading mail took too long. Try again.";
        job.report.warn(message.to_owned());
        job.finish(Some(message.to_owned()), self.clock.now());
        self.jobs.finish(&job).await
    }

    /// Works off a claimed job. An error is one for the operator; the owner reads theirs in the
    /// job.
    pub async fn run(&self, mut job: SyncJob) -> DomainResult<()> {
        let result = if job.is_worn_out() {
            Err(Stop::Failed(DomainError::validation(
                "The server stopped several times while it worked on this.",
            )))
        } else {
            // A restarted job counts from the start again.
            job.report = SyncReport::default();
            self.sync(&mut job).await
        };
        let error = match result {
            Ok(()) => None,
            Err(Stop::Cancelled) => return Ok(()),
            Err(Stop::Failed(error)) => Some(error),
        };
        job.finish(
            error.as_ref().map(DomainError::public_message),
            self.clock.now(),
        );
        self.jobs.finish(&job).await?;
        match error {
            Some(error @ DomainError::Internal { .. }) => Err(error),
            _ => Ok(()),
        }
    }

    async fn sync(&self, job: &mut SyncJob) -> Result<(), Stop> {
        let user = job.user_id;
        let account = self.accounts.get(user, job.account_id).await?;
        let sources = self.sources.list(user).await?;
        let changed = sources
            .iter()
            .map(|source| source.updated_at)
            .fold(account.updated_at, Timestamp::max);
        // New rules, passwords or sources can find statements in mails that were read before.
        let synced = self
            .jobs
            .last_completed(user, account.id)
            .await?
            .filter(|last| last.created_at > changed && last.report.skipped == 0)
            .map(|last| last.created_at.to_zoned(jiff::tz::TimeZone::UTC).date());
        let query = MailQuery::new(&account, self.statements.mail_rules(&account), synced);

        let mut failure = None;
        for source in &sources {
            match self.sync_source(job, &account, source, &query).await {
                // The other sources can still be read.
                Err(Stop::Failed(error)) if !error.is_internal() => {
                    job.report.warn(format!("{}: {error}", source.label));
                    failure = Some(error);
                }
                result => result?,
            }
        }
        failure.map_or(Ok(()), |error| Err(Stop::Failed(error)))
    }

    async fn sync_source(
        &self,
        job: &mut SyncJob,
        account: &Account,
        source: &MailSource,
        query: &MailQuery,
    ) -> Result<(), Stop> {
        let reader = &self.sources.reader;
        let mut mailbox = reader.search(&source.settings, query).await?;
        let count = mailbox.len();
        job.report.found += count as u64;
        self.save_progress(job).await?;
        for _ in 0..count {
            match mailbox.next().await? {
                None => job.report.skipped += 1,
                Some(message) if query.accepts_message(&message) => {
                    job.report.matched += 1;
                    self.store(&mut job.report, account, message).await?;
                }
                Some(_) => {}
            }
            job.report.read += 1;
            self.save_progress(job).await?;
        }
        Ok(())
    }

    async fn save_progress(&self, job: &SyncJob) -> Result<(), Stop> {
        if self.jobs.progress(job.id, &job.report).await? {
            Ok(())
        } else {
            Err(Stop::Cancelled)
        }
    }

    async fn store(
        &self,
        report: &mut SyncReport,
        account: &Account,
        message: Message,
    ) -> DomainResult<()> {
        let is_annual = is_annual(&message);
        for file in message.files {
            let name = file.name.clone();
            let result = self
                .statements
                .stage_mailed(account, file, &message.from, message.sent, is_annual)
                .await;
            match result {
                Ok(Some(true)) => report.pending += 1,
                Ok(Some(false)) => report.known += 1,
                Ok(None) => report.other += 1,
                Err(error) if error.is_internal() => return Err(error),
                Err(error) => {
                    if error.code() == "STATEMENT_MAIL_QUEUE_FULL" {
                        report.skipped += 1;
                    }
                    let sent = message.sent.map(|day| format!(" of {day}"));
                    let sent = sent.unwrap_or_default();
                    report.warn(format!("{name}{sent}: {error}"));
                }
            }
        }
        Ok(())
    }
}

/// Whether a mail says that it brings the statement of a year.
fn is_annual(message: &Message) -> bool {
    let is_named = |text: &str| {
        let text = text.to_lowercase();
        text.contains("annual") || text.contains("year end")
    };
    is_named(&message.subject) || is_named(&message.body)
}
