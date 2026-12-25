//! HTTP adapter: builds the axum app from its dependencies.
//!
//! The server gets its dependencies from [`helpers::bootstrap::ApiContext::create`].
//! Route handlers never wire services themselves.

pub mod config;
pub mod helpers;
pub mod routes;

use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn;
use networthdb_core::domains::cards::services::CardService;
use networthdb_core::domains::encryption::services::EncryptionService;
use networthdb_core::{DomainError, SecretBox};
use networthdb_database::DbPool;
use networthdb_database::repositories::{
    SqlxAccountRepository, SqlxBackupRepository, SqlxDashboardRepository, SqlxLedgerRepository,
    SqlxMailSourceRepository, SqlxRuleRepository, SqlxSealedRepository, SqlxSettingsRepository,
    SqlxStatementRepository, SqlxSyncJobRepository, SqlxTaxonomyRepository,
};
use networthdb_mail::MailSources;
use networthdb_middleware::{
    CorsOptions, catch_panics, cors, method_not_allowed, not_found, request_id, request_logger,
    security_headers,
};
use networthdb_routes::{Books, JobRunner, Repositories, Services};
use rsauth::{RsAuth, VaultService};

pub use crate::config::AppConfig;
use crate::routes::encryption::{Encryption, Turns};

pub struct AppDependencies {
    pub config: AppConfig,
    pub db: DbPool,
    /// Its routes are mounted under `/api` and its guard stands in front of `/api/v1`.
    pub auth: RsAuth,
    /// The keys of encrypted accounts. [`AppConfig`] always turns it on.
    pub vault: Arc<VaultService>,
    pub cards: CardService,
}

/// The app, and the runner of its background jobs, which the caller starts.
pub fn create_app(dependencies: AppDependencies) -> (Router, JobRunner) {
    let AppDependencies {
        config,
        db,
        auth,
        vault,
        cards,
    } = dependencies;

    let cors_options = CorsOptions {
        allow_localhost: config.environment.is_local(),
        allowed_origins: config.cors_allowed_origins,
    };
    let repositories = repositories(&db, Arc::new(config.secrets));
    let sealed = EncryptionService::new(
        Arc::new(SqlxSealedRepository::new(db.clone())),
        Arc::clone(&repositories.sources),
    );
    let services = Services::new(
        repositories,
        Arc::new(cards),
        Arc::new(MailSources::new(config.thunderbird)),
    );
    let books = Books::new(services).with_time_zone(config.program_time_zone);
    let auth_service = Arc::clone(auth.service());
    let jobs = books.jobs.clone().with_owner_check(move |user| {
        let auth = Arc::clone(&auth_service);
        async move {
            auth.user(rsauth::UserId::from(user.uuid()))
                .await
                .map(|user| user.is_some_and(|user| user.is_active()))
                .map_err(|error| DomainError::internal("api.jobs.owner.check.failed", error))
        }
    });

    let encryption = Encryption {
        books,
        service: sealed,
        vault,
        turns: Turns::default(),
    };
    let (router, openapi) = routes::router(&auth, encryption).split_for_parts();
    #[cfg(feature = "docs")]
    let router = if config.environment.is_local() {
        router.merge(routes::docs::router(openapi))
    } else {
        router
    };
    #[cfg(not(feature = "docs"))]
    drop(openapi);

    // `layer` wraps everything added before it, so the last layer is the outermost.
    let app = router
        .method_not_allowed_fallback(method_not_allowed)
        .fallback(not_found)
        .layer(catch_panics())
        .layer(from_fn(request_logger))
        .layer(from_fn(request_id))
        .layer(from_fn(security_headers))
        .layer(cors(cors_options))
        .with_state(db);
    (app, jobs)
}

fn repositories(db: &DbPool, secrets: Arc<dyn SecretBox>) -> Repositories {
    Repositories {
        accounts: Arc::new(SqlxAccountRepository::new(db.clone(), Arc::clone(&secrets))),
        backup: Arc::new(SqlxBackupRepository::new(db.clone(), Arc::clone(&secrets))),
        dashboard: Arc::new(SqlxDashboardRepository::new(db.clone())),
        jobs: Arc::new(SqlxSyncJobRepository::new(db.clone())),
        ledger: Arc::new(SqlxLedgerRepository::new(db.clone())),
        rules: Arc::new(SqlxRuleRepository::new(db.clone())),
        settings: Arc::new(SqlxSettingsRepository::new(db.clone())),
        sources: Arc::new(SqlxMailSourceRepository::new(
            db.clone(),
            Arc::clone(&secrets),
        )),
        statements: Arc::new(SqlxStatementRepository::new(db.clone(), secrets)),
        taxonomy: Arc::new(SqlxTaxonomyRepository::new(db.clone())),
    }
}
