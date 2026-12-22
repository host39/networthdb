use async_trait::async_trait;

use crate::shared::errors::DomainResult;

/// Writes an archive piece by piece, so that it is never in memory as a whole.
#[async_trait]
pub trait ArchiveWriter: Send {
    /// Adds a file and returns the next bytes of the archive.
    async fn add(&mut self, name: String, content: Vec<u8>) -> DomainResult<Vec<u8>>;
    /// Returns the last bytes.
    async fn finish(&mut self) -> DomainResult<Vec<u8>>;
}

#[async_trait]
pub trait ArchiveReader: Send {
    /// `None` when there is no such file. A wrong password is a validation error on the field
    /// `password`.
    async fn read(&mut self, name: &str) -> DomainResult<Option<Vec<u8>>>;
}

/// Files under one password in one file.
#[async_trait]
pub trait ArchiveFormat: Send + Sync {
    fn create(&self, password: &str) -> Box<dyn ArchiveWriter>;
    async fn open(&self, password: &str, content: Vec<u8>) -> DomainResult<Box<dyn ArchiveReader>>;
}
