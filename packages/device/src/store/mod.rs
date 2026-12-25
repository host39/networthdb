//! The books of an encrypted account on this device: the core's repositories over SQLCipher.
//!
//! A transaction has columns and a text index, since there can be millions. Of all else there is
//! little, so it is kept as JSON and sorted and checked in Rust. `records` has a row for each
//! record and knows what the server does not have yet.

mod accounts;
mod backup;
mod dashboard;
mod error;
mod jobs;
mod ledger;
mod mail;
mod records;
mod rules;
mod settings;
mod statements;
mod sync;
#[cfg(test)]
mod sync_tests;
mod taxonomy;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use networthdb_core::{DomainError, DomainResult, UserId};
use networthdb_routes::Repositories;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use tokio::sync::{Mutex, Notify, OwnedMutexGuard, Semaphore};

use crate::store::error::{StoreError, StoreResult};
pub use crate::store::statements::FileSource;
pub use crate::store::sync::{Content, FileTask, Incoming, Outgoing, Task};

const SCHEMA: &str = include_str!("schema.sql");
const MAIL_REVIEW: &str = include_str!("mail_review.sql");
const VERSION: i64 = 2;
/// Requests that read at once.
const READERS: usize = 3;
/// What each connection keeps decrypted in memory, in KiB.
const CACHE: i64 = if cfg!(target_os = "android") {
    32_000
} else {
    128_000
};

/// The journal goes back to this size after a large write.
const JOURNAL: i64 = 64 * 1024 * 1024;

/// The key of the database file.
pub type StoreKey = [u8; 32];

#[derive(Clone)]
pub struct Store {
    /// The owner of every record.
    user: UserId,
    writer: Arc<Mutex<Connection>>,
    readers: Arc<Readers>,
    changed: Arc<Notify>,
    /// Where files come from that are not here yet.
    source: Arc<OnceLock<Arc<dyn FileSource>>>,
}

struct Readers {
    idle: std::sync::Mutex<Vec<Connection>>,
    free: Semaphore,
}

impl Store {
    /// Opens the database or makes a new one.
    pub fn open(path: &Path, key: &StoreKey, user: UserId) -> StoreResult<Self> {
        let mut writer = connect(path, key, OpenFlags::default())?;
        writer.pragma_update(None, "journal_mode", "wal")?;
        // The server has all but the last changes, and a crash of the app alone loses nothing.
        writer.pragma_update(None, "synchronous", "normal")?;
        writer.pragma_update(None, "journal_size_limit", JOURNAL)?;
        // What a first load wrote may still be beside the database, where reading it is slow.
        writer.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        let version: i64 = writer.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if !(0..=VERSION).contains(&version) {
            return Err(StoreError::UnsupportedVersion(version));
        }
        if version < VERSION {
            let transaction = writer.transaction()?;
            if version == 0 {
                transaction.execute_batch(SCHEMA)?;
            }
            transaction.execute_batch(MAIL_REVIEW)?;
            transaction.pragma_update(None, "user_version", VERSION)?;
            transaction.commit()?;
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let idle = (0..READERS)
            .map(|_| connect(path, key, flags))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            user,
            writer: Arc::new(Mutex::new(writer)),
            readers: Arc::new(Readers {
                idle: std::sync::Mutex::new(idle),
                free: Semaphore::new(READERS),
            }),
            changed: Arc::default(),
            source: Arc::default(),
        })
    }

    /// The files that a database at `path` consists of.
    pub fn files(path: &Path) -> [PathBuf; 3] {
        ["", "-wal", "-shm"].map(|suffix| {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            PathBuf::from(name)
        })
    }

    pub fn set_source(&self, source: Arc<dyn FileSource>) {
        // Only the first one counts, and there is only one.
        let _ = self.source.set(source);
    }

    pub fn repositories(&self) -> Repositories {
        let store = Arc::new(self.clone());
        Repositories {
            accounts: Arc::clone(&store) as _,
            backup: Arc::clone(&store) as _,
            dashboard: Arc::clone(&store) as _,
            jobs: Arc::clone(&store) as _,
            ledger: Arc::clone(&store) as _,
            rules: Arc::clone(&store) as _,
            settings: Arc::clone(&store) as _,
            sources: Arc::clone(&store) as _,
            statements: Arc::clone(&store) as _,
            taxonomy: store,
        }
    }

    /// Waits until something changes here that the server has to know.
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    /// Runs `work` on one state of the database.
    pub async fn read<T: Send + 'static>(
        &self,
        key: &'static str,
        work: impl FnOnce(&Connection) -> StoreResult<T> + Send + 'static,
    ) -> DomainResult<T> {
        let failed = |error| DomainError::internal(key, error);
        let readers = Arc::clone(&self.readers);
        let _free = readers
            .free
            .acquire()
            .await
            .map_err(|error| DomainError::internal(key, error))?;
        let pool = Arc::clone(&self.readers);
        let task = move || {
            let connection = pool.take().ok_or(rusqlite::Error::InvalidQuery)?;
            let result = connection
                .unchecked_transaction()
                .map_err(StoreError::from)
                .and_then(|transaction| work(&transaction));
            pool.put(connection);
            result
        };
        let result = tokio::task::spawn_blocking(task).await;
        result.map_err(failed)?.map_err(|error| error.domain(key))
    }

    /// Runs `work`, all of it or nothing, and wakes the sync.
    pub async fn write<T: Send + 'static>(
        &self,
        key: &'static str,
        work: impl FnOnce(&Connection) -> StoreResult<T> + Send + 'static,
    ) -> DomainResult<T> {
        let result = self.write_quietly(key, work).await?;
        self.changed.notify_one();
        Ok(result)
    }

    /// Like [`write`](Self::write), for what the server knows already.
    pub async fn write_quietly<T: Send + 'static>(
        &self,
        key: &'static str,
        work: impl FnOnce(&Connection) -> StoreResult<T> + Send + 'static,
    ) -> DomainResult<T> {
        let mut writer = self.lock().await;
        let task = move || {
            let transaction = writer.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let result = work(&transaction)?;
            transaction.commit()?;
            Ok::<_, StoreError>(result)
        };
        let result = tokio::task::spawn_blocking(task).await;
        result
            .map_err(|error| DomainError::internal(key, error))?
            .map_err(|error| error.domain(key))
    }

    async fn lock(&self) -> OwnedMutexGuard<Connection> {
        Arc::clone(&self.writer).lock_owned().await
    }
}

impl Readers {
    fn take(&self) -> Option<Connection> {
        let mut idle = self.idle.lock().ok()?;
        idle.pop()
    }

    fn put(&self, connection: Connection) {
        if let Ok(mut idle) = self.idle.lock() {
            idle.push(connection);
        }
    }
}

fn connect(path: &Path, key: &StoreKey, flags: OpenFlags) -> StoreResult<Connection> {
    let connection = Connection::open_with_flags(path, flags)?;
    // The key itself and not a password, so there is nothing to derive.
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    connection.pragma_update(None, "key", format!("x'{hex}'"))?;
    connection.pragma_update(None, "cache_size", -CACHE)?;
    connection.pragma_update(None, "temp_store", "memory")?;
    connection.busy_timeout(Duration::from_secs(10))?;
    connection.set_prepared_statement_cache_capacity(64);
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    connection.create_scalar_function("contains_lower", 2, flags, |call| {
        let text = call.get_raw(0).as_str()?.to_lowercase();
        Ok(text.contains(call.get_raw(1).as_str()?))
    })?;
    Ok(connection)
}
