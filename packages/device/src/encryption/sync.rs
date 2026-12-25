//! Keeps the records of an unlocked account the same here and on the server, and finishes what
//! turned encryption on or off, wherever that stopped.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use networthdb_contracts::{EncryptionPhase, PlainSources, SealedChange, SealedRecord};
use networthdb_core::domains::encryption::entities::RecordKind;
use networthdb_core::domains::mail::entities::MailSource;
use networthdb_core::domains::mail::repositories::MailSourceRepository;
use networthdb_core::{DomainError, DomainResult, UserId};
use networthdb_routes::Books;
use rsauth::vault::{Envelope, OsRandom, RecoveryKey};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::encryption::client::Client;
use crate::encryption::ring::Ring;
use crate::error::DeviceError;
use crate::profile::JsonFile;
use crate::store::{Content, FileSource, FileTask, Incoming, Outgoing, Store, Task};

/// How often to ask the server for changes of other devices.
const EVERY: Duration = Duration::from_secs(30);
/// How soon to ask again after somebody else.
const BUSY: Duration = Duration::from_secs(1);
/// Records in one request.
const BATCH: usize = 1000;
/// The most records of a page, which the server decides. A shorter page is the last one.
const PAGE: usize = 2000;
/// Two devices that change the same records all the time get a pause after this many rounds.
const MOST_ROUNDS: usize = 20;

/// What the sync says about itself.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub phase: Option<EncryptionPhase>,
    /// Another device turns encryption on or off.
    pub is_elsewhere: bool,
    pub problem: Option<String>,
}

/// What the loop leaves to whoever runs it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The server has nothing new, and neither has this device.
    Same,
    /// The account has another key or none.
    KeyChanged,
    /// The server accepted the end of the key from this device, which may forget the account.
    Off,
}

/// The key with which everything was sealed once. From then on the plaintext of the server and
/// records under other keys are not believed.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Settled {
    pub kid: Option<String>,
    /// Once the encrypted copy exists, a later report of plaintext cannot start a download.
    #[serde(default)]
    known_sealed: bool,
}

#[derive(Clone)]
pub struct Sync {
    pub user: UserId,
    pub client: Client,
    pub ring: Ring,
    pub store: Store,
    pub books: Books,
    pub sources: Arc<dyn MailSourceRepository>,
    pub settled: Arc<JsonFile<Settled>>,
    pub retired: Arc<JsonFile<Option<Envelope>>>,
    pub view: Arc<Mutex<View>>,
    pub kick: Arc<Notify>,
}

/// Fetches files that only the server has.
pub struct RemoteFiles {
    pub client: Client,
    pub ring: Ring,
}

#[async_trait]
impl FileSource for RemoteFiles {
    async fn fetch(&self, id: Uuid) -> DomainResult<Vec<u8>> {
        let (kid, sealed) = self.client.file(id).await.map_err(|error| match error {
            DeviceError::Domain(error) => error,
            error => DomainError::business_rule(error.to_string(), "SERVER_UNREACHABLE"),
        })?;
        self.ring.open_file(&kid, id, &sealed)
    }
}

impl Sync {
    pub fn view(&self) -> View {
        let view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        view.clone()
    }

    fn set_view(&self, change: impl FnOnce(&mut View)) {
        change(&mut self.view.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Whether all records are here and no device takes them away.
    pub async fn is_ready(&self) -> DomainResult<bool> {
        let phase = self.view().phase;
        let is_sealed = phase.is_none_or(|phase| phase == EncryptionPhase::Sealed);
        if !is_sealed || self.store.task().await?.is_some() {
            return Ok(false);
        }
        let standing = self.store.standing(&self.ring.kid()).await?;
        Ok(standing.is_complete)
    }

    /// Runs until the account has another key or none.
    pub async fn run(&self) -> Outcome {
        loop {
            let mut pause = EVERY;
            let problem = match &self.round().await {
                Ok(Outcome::Same) => None,
                Ok(outcome) => return *outcome,
                // The server takes the plaintext of one person at a time.
                Err(error) if error.has_code("RESTORE_BUSY") => {
                    pause = BUSY;
                    None
                }
                Err(error) => {
                    tracing::warn!(error = %error, "device.sync.failed");
                    Some(match error {
                        DeviceError::Domain(error) => error.public_message(),
                        error => error.to_string(),
                    })
                }
            };
            self.set_view(|view| view.problem = problem);
            tokio::select! {
                () = self.store.changed() => {}
                () = self.kick.notified() => {}
                () = tokio::time::sleep(pause) => {}
            }
        }
    }

    async fn round(&self) -> Result<Outcome, DeviceError> {
        for _ in 0..MOST_ROUNDS {
            match self.step().await {
                Ok(Some(outcome)) => return Ok(outcome),
                Ok(None) => {}
                // It just changed, perhaps by a request whose answer got lost.
                Err(error) if error.has_code("ENCRYPTION_PHASE") => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Outcome::Same)
    }

    /// Goes one step on. `None` means that there may be another one.
    async fn step(&self) -> Result<Option<Outcome>, DeviceError> {
        let status = self.client.status().await?;
        if status.kid.as_deref() != Some(self.ring.kid().as_str()) {
            return Ok(Some(Outcome::KeyChanged));
        }
        let task = self.store.task().await?;
        self.set_view(|view| {
            view.phase = status.phase;
            view.is_elsewhere = false;
        });
        let mut settled = self.read_settled()?;
        let was_sealed = settled.known_sealed || settled.kid.is_some();
        if was_sealed && matches!(status.phase, None | Some(EncryptionPhase::Sealing)) {
            return Err(DomainError::business_rule(
                "The server says that it can read the account, although everything was encrypted. \
                 Nothing was sent.",
                "ENCRYPTION_MIXED_UP",
            )
            .into());
        }
        // Stay Encrypted can deliberately start again after a device sent the plaintext.
        if !was_sealed
            && task != Some(Task::Start)
            && matches!(
                status.phase,
                Some(EncryptionPhase::Sealed | EncryptionPhase::Opening | EncryptionPhase::Opened)
            )
        {
            settled.known_sealed = true;
            self.write_settled(&settled)?;
        }
        match (status.phase, task) {
            (Some(EncryptionPhase::Sealing), Some(Task::TurnOff)) => {
                // The plaintext is still there.
                self.client.cancel_seal().await?;
            }
            (None, Some(Task::TurnOff)) | (Some(EncryptionPhase::Opened), Some(Task::TurnOff)) => {
                self.disable().await?;
                return Ok(Some(Outcome::Off));
            }
            (None, _) => self.start().await?,
            (Some(EncryptionPhase::Sealing), Some(Task::TurnOn)) => {
                self.push().await?;
                match self.client.finish_seal().await {
                    // Start over: the records of the server are complete.
                    Err(error) if error.has_code("RECORDS_MISSING") => self.start().await?,
                    result => result?,
                }
            }
            (Some(EncryptionPhase::Sealing | EncryptionPhase::Opened), Some(Task::Start)) => {
                self.start().await?;
            }
            (Some(EncryptionPhase::Sealed | EncryptionPhase::Opening), Some(Task::TurnOff)) => {
                self.pull(status.version).await?;
                self.open().await?;
            }
            // Also when only the key is left to delete. That ends encryption for every device, so
            // the word of the server is not enough.
            (Some(_), _) if status.phase != Some(EncryptionPhase::Sealed) => {
                self.set_view(|view| view.is_elsewhere = true);
                return Ok(Some(Outcome::Same));
            }
            (Some(_), task) => {
                if task.is_some() {
                    self.store.set_task(None).await?;
                }
                self.pull(status.version).await?;
                if self.push().await? == 0 {
                    self.settle(settled)?;
                    return Ok(Some(Outcome::Same));
                }
            }
        }
        Ok(None)
    }

    fn read_settled(&self) -> DomainResult<Settled> {
        self.settled
            .read()
            .map_err(|error| DomainError::internal("device.folder.failed", error))
    }

    fn write_settled(&self, settled: &Settled) -> DomainResult<()> {
        self.settled
            .write(settled)
            .map_err(|error| DomainError::internal("device.folder.failed", error))
    }

    fn settle(&self, before: Settled) -> DomainResult<()> {
        let kid = Some(self.ring.kid());
        if before.kid != kid {
            self.write_settled(&Settled {
                kid,
                known_sealed: true,
            })?;
        }
        self.retired
            .remove()
            .map_err(|error| DomainError::internal("device.folder.failed", error))
    }

    /// Fetches the plaintext, which is complete until every record is sealed.
    async fn start(&self) -> Result<(), DeviceError> {
        self.store.set_task(Some(Task::Start)).await?;
        let PlainSources { sources } = self.client.seal().await?;
        let version = self.client.status().await?.version;
        let password = one_time_password();
        let backup = self.client.export(&password).await?;
        self.store.clear(version).await?;
        let service = &self.books.services.backup;
        service.restore(self.user, &password, backup, true).await?;
        for source in sources {
            let source: MailSource = serde_json::from_value(source)
                .map_err(|error| DomainError::internal("device.sources.unreadable", error))?;
            let source = MailSource {
                user_id: self.user,
                ..source
            };
            self.sources.save(&source).await?;
        }
        self.store.set_complete().await?;
        Ok(self.store.set_task(Some(Task::TurnOn)).await?)
    }

    /// Brings the plaintext back. The sealed records stay until the server has all of it.
    async fn open(&self) -> Result<(), DeviceError> {
        let standing = self.store.standing(&self.ring.kid()).await?;
        let password = one_time_password();
        let service = &self.books.services.backup;
        let mut export = service.export(self.user, &password).await?;
        let mut backup = Vec::new();
        while let Some(piece) = export.next().await? {
            backup.extend(piece);
        }
        let sources = self.sources.list(self.user).await?;
        let sources = sources.iter().map(serde_json::to_value);
        let sources = PlainSources {
            sources: sources
                .collect::<Result<_, _>>()
                .map_err(|error| DomainError::internal("device.sources.unreadable", error))?,
        };
        let client = &self.client;
        client
            .open(standing.version, &password, &sources, &backup)
            .await
    }

    /// Deletes the key, which nothing needs any more.
    async fn disable(&self) -> Result<(), DeviceError> {
        if let Some(vault) = self.client.vault().await? {
            self.client.check_disable().await?;
            let disable = self.ring.current.disable(&vault.header, None);
            let disable = disable
                .map_err(|error| DomainError::business_rule(error.to_string(), "VAULT_REFUSED"))?;
            self.client.disable(&disable).await?;
        }
        Ok(())
    }

    async fn pull(&self, version: i64) -> Result<(), DeviceError> {
        let kid = self.ring.kid();
        let is_settled = self.read_settled()?.kid.as_ref() == Some(&kid);
        if self.store.standing(&kid).await?.version > version {
            tracing::warn!("device.sync.server.older");
            self.store.rewind().await?;
        }
        loop {
            let standing = self.store.standing(&kid).await?;
            if standing.version >= version && standing.is_complete {
                return Ok(());
            }
            let records = self.client.records(standing.version).await?;
            let is_last = records.len() < PAGE;
            let mut ring = self.ring.clone();
            if is_settled {
                ring.retire();
            }
            let opened = blocking(move || {
                let records = records.iter().map(|record| open_record(&ring, record));
                records.collect::<DomainResult<Vec<_>>>()
            })
            .await?;
            let last = is_last.then_some(version);
            self.store.receive(&kid, opened, last).await?;
            if is_last {
                return Ok(());
            }
        }
    }

    /// Sends what the server does not have and says how much that was.
    async fn push(&self) -> Result<usize, DeviceError> {
        let kid = self.ring.kid();
        let mut count = 0;
        while let Some(task) = self.store.file_task(&kid, true).await? {
            self.send_file(&kid, task).await?;
            count += 1;
        }
        loop {
            let records = self.store.pending(BATCH).await?;
            if records.is_empty() {
                break;
            }
            count += records.len();
            let ring = self.ring.clone();
            let (sent, changes) = blocking(move || {
                let sent = records.iter().map(|item| (item.no, item.content.r));
                let sent: Vec<_> = sent.collect();
                let changes = records.iter().map(|record| seal_record(&ring, record));
                Ok((sent, changes.collect::<DomainResult<Vec<_>>>()?))
            })
            .await?;
            let versions = self.client.write(changes).await?;
            let is_refused = versions.iter().any(Option::is_none);
            self.store.sent(&kid, sent, versions).await?;
            if is_refused {
                // Another device was faster. The next round fetches its changes first.
                return Ok(count);
            }
        }
        while let Some(FileTask::Delete(id)) = self.store.file_task(&kid, false).await? {
            self.client.delete_file(id).await?;
            self.store.file_deleted(id).await?;
            count += 1;
        }
        Ok(count)
    }

    async fn send_file(&self, kid: &str, task: FileTask) -> Result<(), DeviceError> {
        let (id, content) = match task {
            FileTask::Upload(id, content) => (id, content),
            FileTask::Delete(_) => return Ok(()),
            FileTask::Check(id) => {
                let (old, sealed) = self.client.file(id).await?;
                if old == kid {
                    return Ok(self.store.file_sent(kid, id).await?);
                }
                let ring = self.ring.clone();
                (
                    id,
                    blocking(move || ring.open_file(&old, id, &sealed)).await?,
                )
            }
        };
        let ring = self.ring.clone();
        let sealed = blocking(move || ring.seal_file(id, &content)).await?;
        self.client.put_file(id, kid, sealed).await?;
        Ok(self.store.file_sent(kid, id).await?)
    }
}

/// Only the server reads what is under it, and only once, over TLS.
fn one_time_password() -> String {
    RecoveryKey::generate(&mut OsRandom).format()
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> DomainResult<T> + Send + 'static,
) -> DomainResult<T> {
    let result = tokio::task::spawn_blocking(work).await;
    result.map_err(|error| DomainError::internal("device.sync.stopped", error))?
}

fn open_record(ring: &Ring, record: &SealedRecord) -> DomainResult<Incoming> {
    let unreadable = || DomainError::internal("device.sync.record.unreadable", "kind or id");
    let kind = RecordKind::from_number(record.kind.into()).ok_or_else(unreadable)?;
    let id: Uuid = record.id.parse().map_err(|_| unreadable())?;
    let envelope = Envelope {
        kid: record.kid.clone(),
        sealed: record.sealed.clone(),
    };
    let content: Content = ring.open(kind, id, &envelope)?;
    Ok(Incoming {
        version: record.version,
        kind,
        id,
        kid: envelope.kid,
        content,
    })
}

fn seal_record(ring: &Ring, record: &Outgoing) -> DomainResult<SealedChange> {
    let envelope = ring.seal(record.kind, record.id, &record.content)?;
    Ok(SealedChange {
        base: record.base,
        kind: record.kind as i16,
        id: record.id.to_string(),
        kid: envelope.kid,
        sealed: envelope.sealed,
    })
}
