use networthdb_core::DomainError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("the local database uses schema version {0}")]
    UnsupportedVersion(i64),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error("a record cannot be read: {0}")]
    Record(#[from] serde_json::Error),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

pub type StoreResult<T> = Result<T, StoreError>;

impl StoreError {
    pub fn domain(self, key: &'static str) -> DomainError {
        match self {
            Self::Domain(error) => error,
            error => DomainError::internal(key, error),
        }
    }
}

/// A row that the change needs is gone.
pub fn stale() -> StoreError {
    DomainError::business_rule(
        "Something changed in the meantime. Load it again and retry.",
        "STALE",
    )
    .into()
}
