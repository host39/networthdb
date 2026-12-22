//! Backups are ZIP archives with AES-256, which common archive programs open too.

use std::io::{self, Cursor, Read, Write};
use std::mem;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use networthdb_core::domains::backup::books::damaged;
use networthdb_core::ports::archive::{ArchiveFormat, ArchiveReader, ArchiveWriter};
use networthdb_core::{DomainError, DomainResult};
use zip::result::{ZipError, ZipResult};
use zip::write::{SimpleFileOptions, StreamWriter};
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

/// Far more than the records of one person. A small archive can claim to hold any size.
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

pub struct EncryptedZip;

/// The bytes that are written and not yet taken.
#[derive(Clone, Default)]
struct Pieces(Arc<Mutex<Vec<u8>>>);

struct Writer {
    /// `None` after the end or an error.
    zip: Option<ZipWriter<StreamWriter<Pieces>>>,
    pieces: Pieces,
    password: String,
}

struct Reader {
    zip: Arc<Mutex<ZipArchive<Cursor<Vec<u8>>>>>,
    password: String,
}

#[async_trait]
impl ArchiveFormat for EncryptedZip {
    fn create(&self, password: &str) -> Box<dyn ArchiveWriter> {
        let pieces = Pieces::default();
        Box::new(Writer {
            zip: Some(ZipWriter::new_stream(pieces.clone())),
            pieces,
            password: password.to_owned(),
        })
    }

    async fn open(&self, password: &str, content: Vec<u8>) -> DomainResult<Box<dyn ArchiveReader>> {
        let zip = blocking(move || ZipArchive::new(Cursor::new(content))).await?;
        let zip = zip.map_err(|_| {
            DomainError::validation("This file is not a backup.").with_field("file")
        })?;
        Ok(Box::new(Reader {
            zip: Arc::new(Mutex::new(zip)),
            password: password.to_owned(),
        }))
    }
}

#[async_trait]
impl ArchiveWriter for Writer {
    async fn add(&mut self, name: String, content: Vec<u8>) -> DomainResult<Vec<u8>> {
        let mut zip = self.zip.take().ok_or_else(|| failed("it is finished"))?;
        let password = self.password.clone();
        let zip = blocking(move || {
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .with_aes_encryption(AesMode::Aes256, &password);
            zip.start_file(name, options)?;
            zip.write_all(&content)?;
            ZipResult::Ok(zip)
        });
        self.zip = Some(zip.await?.map_err(failed)?);
        Ok(self.pieces.take())
    }

    async fn finish(&mut self) -> DomainResult<Vec<u8>> {
        let zip = self.zip.take().ok_or_else(|| failed("it is finished"))?;
        blocking(move || zip.finish().map(drop))
            .await?
            .map_err(failed)?;
        Ok(self.pieces.take())
    }
}

#[async_trait]
impl ArchiveReader for Reader {
    async fn read(&mut self, name: &str) -> DomainResult<Option<Vec<u8>>> {
        let (zip, name) = (Arc::clone(&self.zip), name.to_owned());
        let password = self.password.clone();
        let read = blocking(move || {
            let mut zip = zip.lock().unwrap_or_else(PoisonError::into_inner);
            let mut content = Vec::new();
            let file = zip.by_name_decrypt(&name, password.as_bytes())?;
            // Reading to the end also checks that nobody changed the file.
            file.take(MAX_FILE_BYTES + 1).read_to_end(&mut content)?;
            ZipResult::Ok(content)
        });
        match read.await? {
            Ok(content) if content.len() as u64 <= MAX_FILE_BYTES => Ok(Some(content)),
            Err(ZipError::FileNotFound) => Ok(None),
            Err(ZipError::InvalidPassword) => {
                Err(DomainError::validation("The password is wrong.").with_field("password"))
            }
            _ => Err(damaged()),
        }
    }
}

impl Pieces {
    fn take(&self) -> Vec<u8> {
        mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Write for Pieces {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut pieces = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        pieces.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> DomainResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| DomainError::internal("backup.archive.stopped", error))
}

fn failed(error: impl Into<networthdb_core::BoxError>) -> DomainError {
    DomainError::internal("backup.archive.write.failed", error)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "a long password";

    async fn archive() -> Vec<u8> {
        let mut writer = EncryptedZip.create(PASSWORD);
        let mut archive = Vec::new();
        for (name, content) in [("a.json", b"first".to_vec()), ("b/c.pdf", vec![7; 100_000])] {
            let piece = writer.add(name.to_owned(), content).await.expect("added");
            archive.extend(piece);
        }
        archive.extend(writer.finish().await.expect("finished"));
        assert!(writer.finish().await.is_err());
        archive
    }

    #[tokio::test]
    async fn reads_what_it_wrote() {
        let archive = archive().await;
        let mut reader = EncryptedZip.open(PASSWORD, archive).await.expect("opens");
        let second = reader.read("b/c.pdf").await.expect("read");
        assert_eq!(second, Some(vec![7; 100_000]));
        let first = reader.read("a.json").await.expect("read");
        assert_eq!(first.as_deref(), Some(b"first".as_slice()));
        assert_eq!(reader.read("d").await.expect("read"), None);
    }

    #[tokio::test]
    async fn refuses_other_passwords_and_changed_files() {
        let mut archive = archive().await;
        assert!(!archive.windows(5).any(|bytes| bytes == b"first"));
        let mut reader = EncryptedZip
            .open("another password", archive.clone())
            .await
            .expect("opens");
        let error = reader.read("a.json").await.expect_err("refused");
        assert_eq!(error.to_string(), "The password is wrong.");

        // Local header (30), name (6), extra field for AES (11), salt (16), check (2), content.
        archive[30 + 6 + 11 + 16 + 2] ^= 1;
        let mut reader = EncryptedZip.open(PASSWORD, archive).await.expect("opens");
        let error = reader.read("a.json").await.expect_err("refused");
        assert_eq!(error.to_string(), "This backup is damaged.");
        assert!(EncryptedZip.open(PASSWORD, b"text".to_vec()).await.is_err());
    }
}
