use std::collections::VecDeque;
use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domains::backup::books::{Books, damaged};
use crate::domains::backup::repositories::BackupRepository;
use crate::domains::statements::entities::{FileFormat, Statement};
use crate::domains::statements::repositories::StatementRepository;
use crate::ports::archive::{ArchiveFormat, ArchiveWriter};
use crate::ports::clock::Clock;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

const MIN_PASSWORD: usize = 12;
const MAX_PASSWORD: usize = 1000;
const MANIFEST: &str = "manifest.json";
const BOOKS: &str = "books.json";
/// Changes with every change of the records in a backup.
const FORMAT: &str = "networthdb.backup.1";

#[derive(Clone, Copy)]
pub enum RestoreMode {
    Backup { replace: bool },
    OpenEncrypted,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: String,
    created_at: Timestamp,
}

/// What a restore brought back.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Restored {
    pub accounts: usize,
    pub transactions: usize,
    pub statements: usize,
    pub files: usize,
}

#[derive(Clone)]
pub struct BackupService {
    repository: Arc<dyn BackupRepository>,
    statements: Arc<dyn StatementRepository>,
    archives: Arc<dyn ArchiveFormat>,
    clock: Arc<dyn Clock>,
}

/// A backup in the making. Take its pieces until there is none left.
pub struct Export {
    user: UserId,
    statements: Arc<dyn StatementRepository>,
    archive: Box<dyn ArchiveWriter>,
    /// The records, then the files.
    records: VecDeque<(String, Vec<u8>)>,
    files: VecDeque<(Statement, FileFormat)>,
    is_finished: bool,
}

impl BackupService {
    pub fn new(
        repository: Arc<dyn BackupRepository>,
        statements: Arc<dyn StatementRepository>,
        archives: Arc<dyn ArchiveFormat>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repository,
            statements,
            archives,
            clock,
        }
    }

    pub async fn export(&self, user: UserId, password: &str) -> DomainResult<Export> {
        let length = password.chars().count();
        if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&length) {
            return Err(DomainError::validation(
                "The password of a backup needs at least 12 characters.",
            )
            .with_field("password")
            .with_context("min", MIN_PASSWORD));
        }
        let books = self.repository.read(user).await?;
        let manifest = Manifest {
            format: FORMAT.to_owned(),
            created_at: self.clock.now(),
        };
        let files = books.files();
        Ok(Export {
            user,
            statements: Arc::clone(&self.statements),
            archive: self.archives.create(password),
            files: files
                .map(|(statement, format)| (statement.clone(), format))
                .collect(),
            records: [(MANIFEST, to_json(&manifest)?), (BOOKS, to_json(&books)?)]
                .map(|(name, content)| (name.to_owned(), content))
                .into(),
            is_finished: false,
        })
    }

    /// Puts the records of a backup in place of all that the owner has. When it fails, nothing has
    /// changed. `replace` says that the owner knows that their records go.
    pub async fn restore(
        &self,
        user: UserId,
        password: &str,
        content: Vec<u8>,
        replace: bool,
    ) -> DomainResult<Restored> {
        self.restore_with_mode(user, password, content, RestoreMode::Backup { replace })
            .await
    }

    pub async fn restore_with_mode(
        &self,
        user: UserId,
        password: &str,
        content: Vec<u8>,
        mode: RestoreMode,
    ) -> DomainResult<Restored> {
        let mut archive = self.archives.open(password, content).await?;
        let manifest = archive.read(MANIFEST).await?.ok_or_else(not_a_backup)?;
        let manifest: Manifest = from_json(&manifest)?;
        if manifest.format != FORMAT {
            return Err(
                DomainError::validation("This backup is from another version of the app.")
                    .with_field("file"),
            );
        }
        let books = archive.read(BOOKS).await?.ok_or_else(damaged)?;
        let books: Books = from_json(&books)?;
        let mut books = books.owned_by(user).checked().map_err(|_| damaged())?;
        if matches!(mode, RestoreMode::Backup { replace: false })
            && self.repository.has_records(user).await?
        {
            return Err(DomainError::business_rule(
                "You already have records. A restore replaces all of them.",
                "RESTORE_REPLACES_RECORDS",
            ));
        }

        let names: Vec<_> = books
            .files()
            .map(|(statement, format)| file_name(statement, format))
            .collect();
        let mut restoration = match self.repository.replace(user, &books).await {
            Err(error)
                if matches!(mode, RestoreMode::OpenEncrypted)
                    && error.code() == "RECORDS_TAKEN" =>
            {
                books.renew_ids();
                self.repository.replace(user, &books).await?
            }
            result => result?,
        };
        let mut files = 0;
        for ((statement, format), name) in books.files().zip(names) {
            let content = archive.read(&name).await?.ok_or_else(damaged)?;
            restoration.add_file(statement, format, &content).await?;
            files += 1;
        }
        restoration.commit().await?;
        Ok(Restored {
            accounts: books
                .accounts
                .iter()
                .filter(|account| account.account_type.is_instrument())
                .count(),
            transactions: books.transactions.len(),
            statements: books.statements.len(),
            files,
        })
    }
}

impl Export {
    /// The next piece, or `None` after the last one.
    pub async fn next(&mut self) -> DomainResult<Option<Vec<u8>>> {
        if let Some((name, content)) = self.records.pop_front() {
            return self.archive.add(name, content).await.map(Some);
        }
        if let Some((statement, format)) = self.files.pop_front() {
            let file = self.statements.file(self.user, statement.id, format).await;
            // A backup without this file would look complete, so a deleted one ends it.
            let content = file?.ok_or_else(|| {
                DomainError::internal("backup.export.file.missing", "deleted during the export")
            })?;
            let name = file_name(&statement, format);
            return self.archive.add(name, content).await.map(Some);
        }
        if self.is_finished {
            return Ok(None);
        }
        self.is_finished = true;
        self.archive.finish().await.map(Some)
    }
}

fn file_name(statement: &Statement, format: FileFormat) -> String {
    let name = format.file_name(statement.period);
    format!("statements/{}/{name}", statement.account_id)
}

fn not_a_backup() -> DomainError {
    DomainError::validation("This file is not a backup.").with_field("file")
}

fn to_json(value: &impl Serialize) -> DomainResult<Vec<u8>> {
    serde_json::to_vec(value)
        .map_err(|error| DomainError::internal("backup.export.write.failed", error))
}

fn from_json<T: for<'a> Deserialize<'a>>(content: &[u8]) -> DomainResult<T> {
    serde_json::from_slice(content).map_err(|_| damaged())
}
