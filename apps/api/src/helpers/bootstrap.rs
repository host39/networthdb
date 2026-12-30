//! The composition root prepares the schema before building the HTTP app.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use networthdb_core::BoxError;
use networthdb_database::operations::migrate;
use networthdb_database::{DbPool, Env};
use networthdb_logger::LoggerOptions;
use networthdb_routes::JobRunner;
use rsauth::RsAuth;
use rsauth::smtp::SmtpMailer;

use crate::config::AppConfig;
use crate::{AppDependencies, create_app};

/// How often expired sessions, old sign-in failures and old jobs are deleted.
const PURGE_INTERVAL: Duration = Duration::from_secs(60 * 60);

pub struct ApiContext {
    pub config: AppConfig,
    pub app: Router,
    pub db: DbPool,
}

impl ApiContext {
    /// Builds the context from the process environment. Must run inside a Tokio runtime.
    pub async fn create() -> Result<Self, BoxError> {
        let config = AppConfig::parse(&Env::load())?;
        networthdb_logger::init(LoggerOptions {
            environment: config.environment,
            level: config.log_level,
        })?;

        let db = networthdb_database::create_pool(&config.db);
        migrate::prepare(&db, config.auto_migrate).await?;
        // Fails when the `auth` schema is not the one this version of rsauth expects.
        let mut builder = RsAuth::builder()
            .pool(db.clone())
            .config(config.auth.clone());
        if let Some(smtp) = &config.smtp {
            builder = builder.mailer(Arc::new(SmtpMailer::start(smtp).await?));
        }
        let auth = builder.build().await?;
        let vault = auth.vault();
        let (app, jobs) = create_app(AppDependencies {
            config: config.clone(),
            db: db.clone(),
            auth: auth.clone(),
            vault: Arc::clone(vault),
            cards: networthdb_cards::load()?,
        });
        purge_hourly(auth, jobs.clone());
        tokio::spawn(jobs.run());

        Ok(Self { config, app, db })
    }
}

fn purge_hourly(auth: RsAuth, jobs: JobRunner) {
    tokio::spawn(async move {
        let mut hourly = tokio::time::interval(PURGE_INTERVAL);
        loop {
            hourly.tick().await;
            if let Err(error) = auth.service().purge().await {
                tracing::warn!(error = %error, "api.auth.purge.failed");
            }
            jobs.purge().await;
        }
    });
}
