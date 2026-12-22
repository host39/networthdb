//! `sqlx` implementations of the repository traits (ports) defined in `networthdb-core`.
//!
//! Driver errors become `DomainError::internal("database.<area>.<operation>.failed", error)`,
//! except the two a client can cause: a taken name, and a row another request changed meanwhile.

mod accounts;
mod backup;
mod dashboard;
mod encryption;
mod ledger;
mod mail;
mod rules;
mod settings;
mod statements;
mod taxonomy;
#[cfg(test)]
mod tests;

use networthdb_core::{DomainError, UserId};
use sqlx::error::ErrorKind;
use uuid::Uuid;

pub use crate::repositories::accounts::SqlxAccountRepository;
pub use crate::repositories::backup::SqlxBackupRepository;
pub use crate::repositories::dashboard::SqlxDashboardRepository;
pub use crate::repositories::encryption::SqlxSealedRepository;
pub use crate::repositories::ledger::SqlxLedgerRepository;
pub use crate::repositories::mail::{SqlxMailSourceRepository, SqlxSyncJobRepository};
pub use crate::repositories::rules::SqlxRuleRepository;
pub use crate::repositories::settings::SqlxSettingsRepository;
pub use crate::repositories::statements::SqlxStatementRepository;
pub use crate::repositories::taxonomy::SqlxTaxonomyRepository;

fn failed(key: &'static str) -> impl Fn(sqlx::Error) -> DomainError {
    move |error| {
        let kind = error.as_database_error().map(|error| error.kind());
        if matches!(kind, Some(ErrorKind::ForeignKeyViolation)) {
            return stale();
        }
        DomainError::internal(key, error)
    }
}

/// A row that the change needs was deleted by another request after it was checked.
fn stale() -> DomainError {
    DomainError::business_rule(
        "Something changed in the meantime. Load it again and retry.",
        "STALE",
    )
}

/// A value from the database that this version cannot read.
fn unreadable(key: &'static str, value: impl std::fmt::Display) -> DomainError {
    DomainError::internal(key, value.to_string())
}

/// What a sealed column belongs to: moved to another row, it does not open.
fn seal_context(column: &str, user: UserId, id: Uuid) -> String {
    format!("{column}:{user}:{id}")
}
