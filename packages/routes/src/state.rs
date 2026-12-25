use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use networthdb_backup::EncryptedZip;
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::domains::accounts::services::AccountService;
use networthdb_core::domains::backup::repositories::BackupRepository;
use networthdb_core::domains::backup::services::BackupService;
use networthdb_core::domains::cards::services::CardService;
use networthdb_core::domains::dashboard::repositories::DashboardRepository;
use networthdb_core::domains::dashboard::services::DashboardService;
use networthdb_core::domains::ledger::repositories::LedgerRepository;
use networthdb_core::domains::ledger::services::LedgerService;
use networthdb_core::domains::mail::repositories::{MailSourceRepository, SyncJobRepository};
use networthdb_core::domains::mail::services::{MailSourceService, SyncService};
use networthdb_core::domains::rules::repositories::RuleRepository;
use networthdb_core::domains::rules::services::RuleService;
use networthdb_core::domains::settings::{SettingsRepository, SettingsService};
use networthdb_core::domains::statements::repositories::StatementRepository;
use networthdb_core::domains::statements::services::StatementService;
use networthdb_core::domains::taxonomy::repositories::TaxonomyRepository;
use networthdb_core::domains::taxonomy::services::TaxonomyService;
use networthdb_core::ports::mail_reader::MailReader;
use networthdb_core::{Clock, SystemClock};
use networthdb_statements::BankStatementReader;

use crate::jobs::JobRunner;

/// Shared state handed to every handler via `State<Books>`.
#[derive(Clone)]
pub struct Books {
    pub services: Arc<Services>,
    pub jobs: JobRunner,
    upload_dir: Option<Arc<Path>>,
    time_zone: TimeZone,
}

impl Books {
    /// The caller starts `jobs`.
    pub fn new(services: Services) -> Self {
        Self {
            jobs: JobRunner::new(services.sync.clone()),
            services: Arc::new(services),
            upload_dir: None,
            time_zone: TimeZone::UTC,
        }
    }

    pub fn with_upload_dir(mut self, directory: PathBuf) -> Self {
        self.upload_dir = Some(directory.into());
        self
    }

    pub(crate) fn upload_dir(&self) -> Option<&Path> {
        self.upload_dir.as_deref()
    }

    pub fn with_time_zone(mut self, time_zone: TimeZone) -> Self {
        self.time_zone = time_zone;
        self
    }

    pub(crate) fn today(&self, date: Option<Date>) -> Date {
        date.unwrap_or_else(|| SystemClock.now().to_zoned(self.time_zone.clone()).date())
    }
}

/// Where the records live.
pub struct Repositories {
    pub accounts: Arc<dyn AccountRepository>,
    pub backup: Arc<dyn BackupRepository>,
    pub dashboard: Arc<dyn DashboardRepository>,
    pub jobs: Arc<dyn SyncJobRepository>,
    pub ledger: Arc<dyn LedgerRepository>,
    pub rules: Arc<dyn RuleRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub sources: Arc<dyn MailSourceRepository>,
    pub statements: Arc<dyn StatementRepository>,
    pub taxonomy: Arc<dyn TaxonomyRepository>,
}

pub struct Services {
    pub accounts: AccountService,
    pub backup: BackupService,
    pub cards: Arc<CardService>,
    pub dashboard: DashboardService,
    pub ledger: LedgerService,
    pub rules: RuleService,
    pub settings: SettingsService,
    pub sources: MailSourceService,
    pub statements: StatementService,
    pub sync: SyncService,
    pub taxonomy: TaxonomyService,
}

impl Services {
    pub fn new(
        repositories: Repositories,
        cards: Arc<CardService>,
        mail: Arc<dyn MailReader>,
    ) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let accounts = AccountService::new(
            repositories.accounts,
            Arc::clone(&repositories.ledger),
            Arc::clone(&cards),
            Arc::clone(&clock),
        );
        let taxonomy = TaxonomyService::new(repositories.taxonomy, Arc::clone(&clock));
        let ledger = LedgerService::new(
            Arc::clone(&repositories.ledger),
            Arc::clone(&repositories.rules),
            accounts.clone(),
            taxonomy.clone(),
            Arc::clone(&clock),
        );
        let backup = BackupService::new(
            repositories.backup,
            Arc::clone(&repositories.statements),
            Arc::new(EncryptedZip),
            Arc::clone(&clock),
        );
        let statements = StatementService::new(
            repositories.statements,
            Arc::new(BankStatementReader),
            accounts.clone(),
            ledger.clone(),
            Arc::clone(&clock),
        );
        let sources = MailSourceService::new(repositories.sources, mail, Arc::clone(&clock));
        Self {
            dashboard: DashboardService::new(
                repositories.dashboard,
                Arc::clone(&repositories.ledger),
                accounts.clone(),
                taxonomy.clone(),
            ),
            rules: RuleService::new(
                repositories.rules,
                repositories.ledger,
                accounts.clone(),
                taxonomy.clone(),
                Arc::clone(&clock),
            ),
            settings: SettingsService::new(repositories.settings),
            sync: SyncService::new(
                repositories.jobs,
                sources.clone(),
                accounts.clone(),
                statements.clone(),
                clock,
            ),
            accounts,
            backup,
            cards,
            ledger,
            sources,
            statements,
            taxonomy,
        }
    }
}
