use std::sync::Arc;

use networthdb_core::domains::accounts::services::AccountService;
use networthdb_core::domains::cards::services::CardService;
use networthdb_core::domains::dashboard::services::DashboardService;
use networthdb_core::domains::ledger::services::LedgerService;
use networthdb_core::domains::rules::services::RuleService;
use networthdb_core::domains::settings::SettingsService;
use networthdb_core::domains::statements::services::StatementService;
use networthdb_core::domains::taxonomy::services::TaxonomyService;
use networthdb_core::{Clock, SecretBox, SystemClock};
use networthdb_database::DbPool;
use networthdb_database::repositories::{
    SqlxAccountRepository, SqlxDashboardRepository, SqlxLedgerRepository, SqlxRuleRepository,
    SqlxSettingsRepository, SqlxStatementRepository, SqlxTaxonomyRepository,
};
use networthdb_statements::BankStatementReader;

/// Shared state handed to every handler via `State<AppState>`.
#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub services: Arc<Services>,
}

pub struct Services {
    pub accounts: AccountService,
    pub cards: Arc<CardService>,
    pub dashboard: DashboardService,
    pub ledger: LedgerService,
    pub rules: RuleService,
    pub settings: SettingsService,
    pub statements: StatementService,
    pub taxonomy: TaxonomyService,
}

impl Services {
    pub fn new(db: &DbPool, secrets: Arc<dyn SecretBox>, cards: Arc<CardService>) -> Self {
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
            statements: StatementService::new(
                Arc::new(SqlxStatementRepository::new(db.clone(), secrets)),
                Arc::new(BankStatementReader),
                accounts.clone(),
                ledger.clone(),
                clock,
            ),
            accounts,
            cards,
            ledger,
            taxonomy,
        }
    }
}
