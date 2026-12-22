use std::sync::Arc;

use networthdb_backup::EncryptedZip;
use networthdb_core::domains::accounts::services::AccountService;
use networthdb_core::domains::backup::services::BackupService;
use networthdb_core::domains::cards::services::CardService;
use networthdb_core::domains::dashboard::services::DashboardService;
use networthdb_core::domains::ledger::services::LedgerService;
use networthdb_core::domains::mail::services::{MailSourceService, SyncService};
use networthdb_core::domains::rules::services::RuleService;
use networthdb_core::domains::settings::SettingsService;
use networthdb_core::domains::statements::services::StatementService;
use networthdb_core::domains::taxonomy::services::TaxonomyService;
use networthdb_core::ports::mail_reader::MailReader;
use networthdb_core::{Clock, SecretBox, SystemClock};
use networthdb_database::DbPool;
use networthdb_database::repositories::{
    SqlxAccountRepository, SqlxBackupRepository, SqlxDashboardRepository, SqlxLedgerRepository,
    SqlxMailSourceRepository, SqlxRuleRepository, SqlxSettingsRepository, SqlxStatementRepository,
    SqlxSyncJobRepository, SqlxTaxonomyRepository,
};
use networthdb_statements::BankStatementReader;

use crate::helpers::jobs::JobRunner;

/// Shared state handed to every handler via `State<AppState>`.
#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub services: Arc<Services>,
    pub jobs: JobRunner,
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
        db: &DbPool,
        secrets: Arc<dyn SecretBox>,
        cards: Arc<CardService>,
        mail: Arc<dyn MailReader>,
    ) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let ledger_repository = Arc::new(SqlxLedgerRepository::new(db.clone()));
        let rule_repository = Arc::new(SqlxRuleRepository::new(db.clone()));
        let accounts = AccountService::new(
            Arc::new(SqlxAccountRepository::new(db.clone(), Arc::clone(&secrets))),
            ledger_repository.clone(),
            Arc::clone(&cards),
            Arc::clone(&clock),
        );
        let taxonomy = TaxonomyService::new(
            Arc::new(SqlxTaxonomyRepository::new(db.clone())),
            Arc::clone(&clock),
        );
        let ledger = LedgerService::new(
            ledger_repository.clone(),
            rule_repository.clone(),
            accounts.clone(),
            taxonomy.clone(),
            Arc::clone(&clock),
        );
        let statement_repository = Arc::new(SqlxStatementRepository::new(
            db.clone(),
            Arc::clone(&secrets),
        ));
        let backup = BackupService::new(
            Arc::new(SqlxBackupRepository::new(db.clone(), Arc::clone(&secrets))),
            statement_repository.clone(),
            Arc::new(EncryptedZip),
            Arc::clone(&clock),
        );
        let statements = StatementService::new(
            statement_repository,
            Arc::new(BankStatementReader),
            accounts.clone(),
            ledger.clone(),
            Arc::clone(&clock),
        );
        let sources = MailSourceService::new(
            Arc::new(SqlxMailSourceRepository::new(db.clone(), secrets)),
            mail,
            Arc::clone(&clock),
        );
        Self {
            dashboard: DashboardService::new(
                Arc::new(SqlxDashboardRepository::new(db.clone())),
                ledger_repository.clone(),
                accounts.clone(),
                taxonomy.clone(),
                Arc::clone(&clock),
            ),
            rules: RuleService::new(
                rule_repository,
                ledger_repository,
                accounts.clone(),
                taxonomy.clone(),
                Arc::clone(&clock),
            ),
            settings: SettingsService::new(Arc::new(SqlxSettingsRepository::new(db.clone()))),
            sync: SyncService::new(
                Arc::new(SqlxSyncJobRepository::new(db.clone())),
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
