use crate::shared::errors::DomainResult;

/// Seals what must not be readable in the database.
pub trait SecretBox: Send + Sync {
    /// `context` names the record. A value only opens with the context it was sealed with, so it
    /// cannot be moved to another record.
    fn seal(&self, plaintext: &[u8], context: &str) -> DomainResult<Vec<u8>>;
    fn open(&self, sealed: &[u8], context: &str) -> DomainResult<Vec<u8>>;
}
