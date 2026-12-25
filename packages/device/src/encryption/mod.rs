//! End-to-end encryption of the signed-in person's account on this device
//! (docs/adr/015-end-to-end-encryption.md).

mod client;
mod programs;
mod ring;
mod sync;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, Request, Response};
use networthdb_contracts::{
    DeviceEncryption, DeviceEncryptionState, DeviceProgram, EncryptionPhase, NewKeyRequest,
    ProgramAccess, UnlockRequest, UnlockWay, UnlockWayKind,
};
use networthdb_core::domains::cards::services::CardService;
use networthdb_core::{DomainError, DomainResult, UserId};
use networthdb_mail::MailSources;
use networthdb_middleware::{Caller, method_not_allowed, not_found};
use networthdb_routes::{Books, MAX_BODY_BYTES, Services};
use rsauth::base64url;
use rsauth::vault::{
    self, Envelope, Header, Keys, OsRandom, RecoveryKey, RetiredKey, Secret, Slot, SlotKind,
    Standing, VaultError, new_id, standing,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify, RwLock};
use tokio::task::AbortHandle;
use tower::ServiceExt;
use url::Url;
use uuid::Uuid;

use crate::encryption::client::{Client, Vault};
use crate::encryption::programs::{Listener, Pass};
use crate::encryption::ring::Ring;
use crate::encryption::sync::{Outcome, RemoteFiles, Settled, Sync, View, blocking};
use crate::error::DeviceError;
use crate::profile::JsonFile;
use crate::remote::Remote;
use crate::secrets::SecretStore;
use crate::store::{Store, StoreKey, Task};

/// The note with the answer to who is signed in.
const PERSON: &str = "person";

type Answer<T> = Result<T, DeviceError>;

pub struct Encryption {
    remote: Arc<Remote>,
    secrets: Arc<dyn SecretStore>,
    folder: PathBuf,
    mail_folder: Option<PathBuf>,
    cards: Arc<CardService>,
    /// One change of the state at a time.
    turn: Mutex<()>,
    account: RwLock<Option<Arc<Account>>>,
}

/// The account of the person whose session the window uses.
struct Account {
    user: UserId,
    client: Client,
    state: RwLock<State>,
    /// Waits for current requests before discarding the local books.
    books: RwLock<()>,
}

#[derive(Clone)]
enum State {
    /// Nobody could ask the server yet.
    Unknown,
    Off,
    Locked,
    /// An unlock verified another key, which the person must explicitly approve.
    KeyChange(String),
    /// The server says that encryption is off. Only the person can tell whether that is true.
    Unproven,
    /// SQLite could not recognize the file with its saved database key.
    Damaged,
    Open(Arc<Open>),
}

/// An unlocked account.
struct Open {
    sync: Sync,
    routes: Router,
    is_remembered: bool,
    tasks: Vec<AbortHandle>,
    books: Books,
    programs: Mutex<Option<Result<Listener, String>>>,
}

impl Drop for Open {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// What a device remembers of an account besides its key.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Memory {
    /// The highest epoch of the vault that a key confirmed. A server that shows an older one is
    /// not believed.
    seen: i64,
    /// The newest key this account actually opened here, even after sign-out.
    key_id: Option<String>,
    /// Whether a key was successfully written to the system store.
    has_persisted_key: Option<bool>,
    /// The key was made here, and the server has not said yet that it knows it.
    is_new: bool,
    /// The key of the database, sealed with the key of the account.
    store: Option<Envelope>,
    /// The [`Pass`] of a program on this computer, sealed like that too.
    program: Option<Envelope>,
}

/// The name that the person typed to sign in at a server. The server says which account that is,
/// and could name one that is not encrypted.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct Name {
    server: String,
    name: String,
}

/// The names on this device, also after signing out.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Names {
    /// The last one that signed in, or none for another way to sign in.
    current: Option<Name>,
    /// Those whose account was encrypted.
    encrypted: Vec<Name>,
    /// Signed-in names also pin a key, since the server supplies the account ID.
    #[serde(default)]
    key_ids: Vec<(Name, String)>,
}

/// Which account the last session belonged to, for a start without the server.
#[derive(Deserialize, Serialize)]
struct Remembered {
    keys: String,
    session: String,
}

impl Name {
    fn is_at(&self, server: &Url) -> bool {
        self.server == server.as_str()
    }
}

impl Encryption {
    pub fn new(
        remote: Arc<Remote>,
        secrets: Arc<dyn SecretStore>,
        folder: PathBuf,
        mail_folder: Option<PathBuf>,
    ) -> DomainResult<Self> {
        Ok(Self {
            remote,
            secrets,
            folder,
            mail_folder,
            cards: Arc::new(networthdb_cards::load()?),
            turn: Mutex::default(),
            account: RwLock::default(),
        })
    }

    fn memory(&self, user: UserId) -> JsonFile<Memory> {
        JsonFile::new(self.folder.join(format!("{user}.json")))
    }

    fn settled(&self, user: UserId) -> JsonFile<Settled> {
        JsonFile::new(self.folder.join(format!("{user}.settled.json")))
    }

    fn retired(&self, user: UserId, kid: &str) -> JsonFile<Option<Envelope>> {
        JsonFile::new(self.folder.join(format!("{user}.{kid}.retired.json")))
    }

    fn ring(&self, user: UserId, keys: Keys, retired: &[RetiredKey]) -> Answer<Ring> {
        let mut ring = Ring::new(keys, retired);
        if let Some(sealed) = self
            .retired(user, &ring.kid())
            .read()
            .map_err(folder_failed)?
        {
            ring.restore_retired(user.uuid(), &sealed)?;
        }
        Ok(ring)
    }

    fn names(&self) -> JsonFile<Names> {
        JsonFile::new(self.folder.join("names.json"))
    }

    fn last(&self) -> JsonFile<Uuid> {
        JsonFile::new(self.folder.join("last.json"))
    }

    /// Remembers what the person typed to sign in at `server`.
    pub fn sign_in(&self, server: &Url, name: Option<&str>) -> Answer<()> {
        let mut names = self.names().read().map_err(folder_failed)?;
        names.current = name.map(|name| Name {
            server: server.to_string(),
            name: name.trim().to_lowercase(),
        });
        Ok(self.names().write(&names).map_err(folder_failed)?)
    }

    /// What this device knows of the account, or of the one that had the same name before.
    fn recall(&self, account: &Account) -> Answer<Memory> {
        let mut memory = self.memory(account.user).read().map_err(folder_failed)?;
        let names = self.names().read().map_err(folder_failed)?;
        let name = names
            .current
            .filter(|name| name.is_at(&account.client.server));
        if name.is_some_and(|name| names.encrypted.contains(&name)) {
            memory.seen = memory.seen.max(1);
        }
        Ok(memory)
    }

    fn is_current_key(&self, account: &Account, memory: &Memory, kid: &str) -> Answer<bool> {
        self.pins_match(account, memory, |key| key == kid)
    }

    fn pins_match(
        &self,
        account: &Account,
        memory: &Memory,
        accepts: impl Fn(&str) -> bool,
    ) -> Answer<bool> {
        let settled = self.settled(account.user).read().map_err(folder_failed)?;
        let account_key = memory
            .key_id
            .as_deref()
            .or_else(|| memory.store.as_ref().map(|store| store.kid.as_str()))
            .or(settled.kid.as_deref());
        let names = self.names().read().map_err(folder_failed)?;
        let name_key = names
            .current
            .as_ref()
            .filter(|name| name.is_at(&account.client.server))
            .and_then(|current| names.key_ids.iter().find(|(name, _)| name == current))
            .map(|(_, key)| key.as_str());
        Ok([account_key, name_key].into_iter().flatten().all(accepts))
    }

    fn pin_name(&self, account: &Account, kid: &str) -> Answer<()> {
        let mut names = self.names().read().map_err(folder_failed)?;
        if let Some(name) = names
            .current
            .clone()
            .filter(|name| name.is_at(&account.client.server))
        {
            names.key_ids.retain(|(old, _)| old != &name);
            names.key_ids.push((name, kid.to_owned()));
            self.names().write(&names).map_err(folder_failed)?;
        }
        Ok(())
    }

    /// Remembers that the account is encrypted, whatever the server says later.
    fn keep_encrypted(&self, account: &Account, memory: &Memory) -> Answer<()> {
        self.memory(account.user)
            .write(memory)
            .map_err(folder_failed)?;
        let mut names = self.names().read().map_err(folder_failed)?;
        let name = names.current.clone();
        if let Some(name) = name.filter(|name| name.is_at(&account.client.server))
            && !names.encrypted.contains(&name)
        {
            names.encrypted.push(name);
            self.names().write(&names).map_err(folder_failed)?;
        }
        Ok(())
    }

    fn database(&self, user: UserId) -> PathBuf {
        self.folder.join(format!("{user}.db"))
    }

    fn remembered(&self, user: UserId) -> Option<Remembered> {
        let value = self.secrets.read(&user.to_string())?;
        serde_json::from_str(&value).ok()
    }

    /// The account of the session, which may be a new one.
    async fn account(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Answer<Arc<Account>> {
        let known = |account: &Option<Arc<Account>>| {
            let account = account.as_ref()?;
            let is_same = account.client.server == *server && account.client.token() == *token;
            is_same.then(|| Arc::clone(account))
        };
        if let Some(account) = known(&*self.account.read().await) {
            return Ok(account);
        }
        let _turn = self.turn.lock().await;
        if let Some(account) = known(&*self.account.read().await) {
            return Ok(account);
        }
        let client = Client::new(Arc::clone(&self.remote), server.clone(), token.clone());
        let last = self.last();
        let user = match client.who().await {
            Ok(user) => user,
            // Without the server, the last person goes on where they were.
            Err(error @ DeviceError::Unreachable(_)) => {
                let user = last.read().ok().filter(|user| !user.is_nil());
                let remembered = user.and_then(|user| self.remembered(UserId::new(user)));
                let is_same = |remembered: &Remembered| {
                    Some(remembered.session.as_str()) == token.to_str().ok()
                };
                match user.filter(|_| remembered.as_ref().is_some_and(is_same)) {
                    Some(user) => user,
                    None => return Err(error),
                }
            }
            Err(error) => return Err(error),
        };
        let user = UserId::new(user);
        last.write(&user.uuid()).map_err(folder_failed)?;
        let mut current = self.account.write().await;
        if let Some(account) = current.as_ref().filter(|account| account.user == user) {
            // The same person signed in again.
            account.client.set_token(token.clone());
            if let State::Open(open) = &*account.state.read().await {
                if self.remember(user, &open.sync.ring.current, token) {
                    let mut memory = self.memory(user).read().map_err(folder_failed)?;
                    memory.has_persisted_key = Some(true);
                    self.memory(user).write(&memory).map_err(folder_failed)?;
                }
                open.sync.kick.notify_one();
            }
            return Ok(Arc::clone(account));
        }
        let account = Arc::new(Account {
            user,
            client,
            state: RwLock::new(State::Unknown),
            books: RwLock::default(),
        });
        let before = current.replace(Arc::clone(&account));
        drop(current);
        if let Some(before) = before {
            self.set_state(&before, State::Unknown).await;
        }
        if let Err(error) = self.look(&account, false).await {
            tracing::warn!(error = %error, "device.encryption.look.failed");
        }
        Ok(account)
    }

    fn remember(&self, user: UserId, keys: &Keys, token: &HeaderValue) -> bool {
        let remembered = Remembered {
            keys: keys.export().to_string(),
            session: token.to_str().unwrap_or_default().to_owned(),
        };
        let value = serde_json::to_string(&remembered);
        value.is_ok_and(|value| self.secrets.write(&user.to_string(), &value))
    }

    /// The key that this device holds.
    async fn held(&self, account: &Account) -> Option<Keys> {
        if let State::Open(open) = &*account.state.read().await {
            return Some(open.sync.ring.current.clone());
        }
        let remembered = self.remembered(account.user)?;
        Keys::import(&remembered.keys).ok()
    }

    /// Reads the vault and decides what the device may do. The caller has the turn. `has_ended` is
    /// `true` only right after the server accepted the end of the key from this device. It is never
    /// stored: a server can keep an end that it refused, and show it later.
    async fn look(self: &Arc<Self>, account: &Arc<Account>, has_ended: bool) -> Answer<()> {
        let mut held = self.held(account).await;
        let mut memory = self.recall(account)?;
        let read = async {
            let vault = account.client.vault().await?;
            let retired = account.client.retired().await?;
            Ok((vault, retired))
        };
        let (vault, retired) = match read.await {
            Ok(read) => read,
            Err(error @ DeviceError::Unreachable(_)) => {
                // What is here already can be read without the server.
                let is_closed = !matches!(&*account.state.read().await, State::Open(_));
                if let Some(keys) = held.filter(|_| is_closed && memory.store.is_some()) {
                    let ring = self.ring(account.user, keys, &[])?;
                    if self.pins_match(account, &memory, |key| ring.has(key))? {
                        return self.open(account, ring, memory).await;
                    }
                }
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        let header = vault.as_ref().map(|vault| &vault.header);
        if memory.is_new && header.is_none() {
            // The server never got it.
            self.forget(account.user)?;
            (held, memory) = (None, Memory::default());
        }
        if let Some(header) = header
            && !self.is_current_key(account, &memory, &header.kid)?
        {
            // A replacement made here leaves a local record, which survives a lost response.
            let local = held
                .as_ref()
                .filter(|keys| keys.kid().to_string() == header.kid);
            let trusted = match local {
                Some(keys) => {
                    let ring = self.ring(account.user, keys.clone(), &[])?;
                    self.pins_match(account, &memory, |key| ring.has(key))?
                }
                None => false,
            };
            if !trusted {
                self.set_state(account, State::Locked).await;
                return Ok(());
            }
        }
        match standing(held.as_ref(), memory.seen, header, &retired, has_ended) {
            Ok(Standing::Off) => {
                self.forget(account.user)?;
                self.set_state(account, State::Off).await;
            }
            Ok(Standing::Locked) => {
                memory.seen = memory.seen.max(1);
                self.keep_encrypted(account, &memory)?;
                self.set_state(account, State::Locked).await;
            }
            Ok(Standing::Unlocked) => {
                let (Some(keys), Some(header)) = (held, header) else {
                    return Ok(());
                };
                memory.seen = header.epoch;
                let ring = self.ring(account.user, keys, &retired)?;
                self.open(account, ring, memory).await?;
            }
            Ok(Standing::Ended) | Err(VaultError::Unproven) => {
                self.set_state(account, State::Unproven).await;
            }
            Err(error) => {
                self.set_state(account, State::Unknown).await;
                return Err(refused(&error).into());
            }
        }
        Ok(())
    }

    async fn set_state(&self, account: &Account, state: State) {
        let previous = std::mem::replace(&mut *account.state.write().await, state);
        if let State::Open(open) = previous
            && let Some(Ok(listener)) = open.programs.lock().await.take()
        {
            listener.stop().await;
        }
    }

    fn remove_database(&self, user: UserId) -> Answer<()> {
        for file in Store::files(&self.database(user)) {
            match std::fs::remove_file(file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(folder_failed(error).into());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Rebuilds the local database only after the person confirms the loss of local changes.
    pub async fn reload_books(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Answer<()> {
        let account = self.account(server, token).await?;
        let _turn = self.turn.lock().await;
        if !matches!(&*account.state.read().await, State::Damaged) {
            return Err(changed().into());
        }
        self.remove_database(account.user)?;
        self.set_state(&account, State::Unknown).await;
        Ok(())
    }

    /// Opens the database with `ring`, starts to sync it and answers the window from it.
    async fn open(
        self: &Arc<Self>,
        account: &Arc<Account>,
        ring: Ring,
        mut memory: Memory,
    ) -> Answer<()> {
        let user = account.user;
        // The tasks of the one before end first.
        self.set_state(account, State::Unknown).await;
        if memory.store.is_none() && !memory.is_new && memory.has_persisted_key.is_none() {
            memory.has_persisted_key = Some(false);
        }
        let path = self.database(user);
        let key = match &memory.store {
            Some(sealed) => {
                let key: String = ring.open_here(user.uuid(), sealed)?;
                base64url::decode(&key)
                    .and_then(|key| StoreKey::try_from(key).ok())
                    .ok_or_else(store_key_missing)?
            }
            None if path.try_exists().map_err(folder_failed)? => {
                return Err(store_key_missing().into());
            }
            None => {
                let key = random_key();
                memory.store = Some(ring.seal_here(user.uuid(), &base64url::encode(&key))?);
                self.keep_encrypted(account, &memory)?;
                key
            }
        };
        let store = blocking(move || Ok(Store::open(&path, &key, user))).await?;
        let store = match store {
            Ok(store) => store,
            Err(error) if error.is_not_database() => {
                self.set_state(account, State::Damaged).await;
                return Err(store_damaged().into());
            }
            Err(error) => return Err(error.domain("device.store.open.failed").into()),
        };
        let pass = memory.program.as_ref();
        let pass = pass
            .and_then(|sealed| ring.open_here::<Pass>(user.uuid(), sealed).ok())
            .map(Pass::use_socket);
        let program = pass.as_ref().map(|pass| ring.seal_here(user.uuid(), pass));
        memory.program = program.transpose()?;
        memory.is_new = false;
        memory.key_id = Some(ring.kid());
        memory.store = Some(ring.seal_here(user.uuid(), &base64url::encode(&key))?);
        store.use_key(&ring.kid()).await?;
        let is_remembered = self.remember(user, &ring.current, &account.client.token());
        if is_remembered {
            memory.has_persisted_key = Some(true);
        }
        self.keep_encrypted(account, &memory)?;
        self.pin_name(account, &ring.kid())?;

        store.set_source(Arc::new(RemoteFiles {
            client: account.client.clone(),
            ring: ring.clone(),
        }));
        let repositories = store.repositories();
        let sources = Arc::clone(&repositories.sources);
        let mail = Arc::new(MailSources::new(self.mail_folder.clone()));
        let books = Books::new(Services::new(repositories, Arc::clone(&self.cards), mail))
            .with_upload_dir(self.folder.clone())
            .with_time_zone(jiff::tz::TimeZone::system());
        let retired = self.retired(user, &ring.kid());
        let sync = Sync {
            user,
            client: account.client.clone(),
            ring,
            store,
            books: books.clone(),
            sources,
            settled: Arc::new(self.settled(user)),
            retired: Arc::new(retired),
            view: Arc::default(),
            kick: Arc::new(Notify::new()),
        };
        let jobs = tokio::spawn(books.jobs.clone().run());
        let watch = tokio::spawn({
            // Weak, since the account holds this task.
            let (encryption, account) = (Arc::downgrade(self), Arc::downgrade(account));
            let sync = sync.clone();
            async move {
                let outcome = sync.run().await;
                // On its own, since the new state ends this task.
                let kept = (encryption.upgrade(), account.upgrade());
                if let (Some(encryption), Some(account)) = kept {
                    tokio::spawn(encryption.follow(account, outcome));
                }
            }
        });
        let open = Open {
            sync,
            routes: routes(books.clone()),
            books,
            programs: Mutex::default(),
            is_remembered,
            tasks: vec![jobs.abort_handle(), watch.abort_handle()],
        };
        if let Some(pass) = pass {
            let listener =
                Listener::start(&self.folder, pass, open.sync.clone(), open.books.clone())
                    .map_err(|error| error.to_string());
            *open.programs.lock().await = Some(listener);
        }
        self.set_state(account, State::Open(Arc::new(open))).await;
        Ok(())
    }

    /// Boxed, since looking may open the account, which follows it again.
    fn follow(
        self: Arc<Self>,
        account: Arc<Account>,
        outcome: Outcome,
    ) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            let _turn = self.turn.lock().await;
            if !self
                .account
                .read()
                .await
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, &account))
            {
                return;
            }
            tracing::info!(?outcome, "device.encryption.changed");
            let has_ended = outcome == Outcome::Off;
            if let Err(error) = self.look(&account, has_ended).await {
                tracing::warn!(error = %error, "device.encryption.look.failed");
                if matches!(&*account.state.read().await, State::Open(_)) {
                    self.set_state(&account, State::Unknown).await;
                }
            }
        })
    }

    /// Answers a request for the books, or gives it back for the server.
    pub async fn handle(
        self: &Arc<Self>,
        server: &Url,
        request: Request<Bytes>,
    ) -> Answer<Result<Response<Body>, Request<Bytes>>> {
        let token = token(&request).ok_or(DeviceError::SignedOut)?;
        let account = match self.account(server, &token).await {
            Ok(account) => account,
            // Also when it refuses the session: it would still get to read the request.
            Err(error) => return Err(error),
        };
        let _books = account.books.read().await;
        let state = account.state.read().await.clone();
        match state {
            State::Off => Ok(Err(request)),
            State::Open(open) if open.sync.is_ready().await? => {
                let mut request = request.map(Body::from);
                request.extensions_mut().insert(Caller(account.user));
                let Ok(response) = open.routes.clone().oneshot(request).await;
                Ok(Ok(response))
            }
            _ => Err(DomainError::business_rule(
                "This account is encrypted. Unlock it first.",
                "ENCRYPTION_REQUIRED",
            )
            .into()),
        }
    }

    pub async fn status(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
    ) -> Answer<DeviceEncryption> {
        let account = self.account(server, token).await?;
        // A server that hid the key may show it again.
        let is_open_question = |state: &State| matches!(state, State::Unknown | State::Unproven);
        if is_open_question(&*account.state.read().await) {
            let _turn = self.turn.lock().await;
            if is_open_question(&*account.state.read().await) {
                self.look(&account, false).await?;
            }
        }
        let state = account.state.read().await.clone();
        let mut status = DeviceEncryption {
            state: DeviceEncryptionState::Off,
            is_elsewhere: false,
            problem: None,
            unsent: 0,
            is_remembered: false,
            ways: Vec::new(),
        };
        match state {
            State::Unknown | State::Off => {}
            State::Damaged => return Err(store_damaged().into()),
            State::Unproven => status.state = DeviceEncryptionState::Unproven,
            State::Locked | State::KeyChange(_) => status.state = DeviceEncryptionState::Locked,
            State::Open(open) => {
                let View {
                    phase,
                    is_elsewhere,
                    problem,
                } = open.sync.view();
                let task = open.sync.store.task().await?;
                let is_ready = open.sync.is_ready().await?;
                status.state = match (phase, task) {
                    _ if is_ready => DeviceEncryptionState::On,
                    (Some(EncryptionPhase::Opening | EncryptionPhase::Opened), _)
                    | (_, Some(Task::TurnOff)) => DeviceEncryptionState::TurningOff,
                    (Some(EncryptionPhase::Sealed), None) => DeviceEncryptionState::Loading,
                    _ => DeviceEncryptionState::TurningOn,
                };
                let standing = open.sync.store.standing(&open.sync.ring.kid()).await?;
                status.unsent = standing.changed;
                status.is_remembered = open.is_remembered;
                (status.is_elsewhere, status.problem) = (is_elsewhere, problem);
            }
        }
        Ok(status)
    }

    /// The ways to unlock the account.
    pub async fn ways(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
    ) -> Answer<Vec<UnlockWay>> {
        let account = self.account(server, token).await?;
        let vault = account.client.vault().await?;
        Ok(vault.as_ref().map(list_ways).unwrap_or_default())
    }

    /// Makes a key and lets the sync turn encryption on with it.
    pub async fn turn_on(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
        input: NewKeyRequest,
    ) -> Answer<()> {
        let account = self.account(server, token).await?;
        let _turn = self.turn.lock().await;
        if !matches!(&*account.state.read().await, State::Off) {
            return Err(changed().into());
        }
        let mut memory = self.recall(&account)?;
        let epoch = account.client.next_epoch().await?.max(memory.seen + 1);
        let (keys, slots) = new_keys(input).await?;
        let vault = keys.create(slots, epoch).map_err(|error| refused(&error))?;
        // Remembered first: the vault may exist although the answer gets lost.
        memory.is_new = true;
        memory.has_persisted_key =
            Some(self.remember(account.user, &keys, &account.client.token()));
        self.memory(account.user)
            .write(&memory)
            .map_err(folder_failed)?;
        if let Err(error) = account.client.create(&vault).await {
            self.set_state(&account, State::Unknown).await;
            return Err(error);
        }
        memory.seen = epoch;
        self.open(&account, Ring::new(keys, &[]), memory).await
    }

    pub async fn turn_off(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Answer<()> {
        let (account, open) = self.opened(server, token).await?;
        let _turn = self.turn.lock().await;
        account.client.check_disable().await?;
        open.sync.store.set_task(Some(Task::TurnOff)).await?;
        open.sync.kick.notify_one();
        Ok(())
    }

    /// Goes on with what another device started, from here.
    pub async fn take_over(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Answer<()> {
        let (account, open) = self.opened(server, token).await?;
        let task = match open.sync.view().phase {
            Some(EncryptionPhase::Sealing) => Task::Start,
            Some(EncryptionPhase::Opening | EncryptionPhase::Opened) => {
                account.client.check_disable().await?;
                Task::TurnOff
            }
            _ => return Err(changed().into()),
        };
        open.sync.store.set_task(Some(task)).await?;
        open.sync.kick.notify_one();
        Ok(())
    }

    /// Keeps the account encrypted after all.
    pub async fn stay_on(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Answer<()> {
        let (account, open) = self.opened(server, token).await?;
        let store = &open.sync.store;
        let next = match (open.sync.view().phase, store.task().await?) {
            // The server refused to end the key, and has the plaintext that this device gave it.
            (Some(EncryptionPhase::Opened), Some(Task::TurnOff)) => {
                let settled = self.settled(account.user);
                settled.write(&Settled::default()).map_err(folder_failed)?;
                Some(Task::Start)
            }
            (Some(EncryptionPhase::Opened), _) => return Err(changed().into()),
            (Some(EncryptionPhase::Opening), _) => {
                account.client.cancel_open().await?;
                None
            }
            _ => None,
        };
        store.set_task(next).await?;
        open.sync.kick.notify_one();
        Ok(())
    }

    pub async fn unlock(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
        input: UnlockRequest,
        approve_key: bool,
    ) -> Answer<()> {
        let account = self.account(server, token).await?;
        let _turn = self.turn.lock().await;
        let vault = account.client.vault().await?.ok_or_else(changed)?;
        let retired = account.client.retired().await?;
        let mut memory = self.recall(&account)?;
        let header = vault.header;
        let changed_key = !self.is_current_key(&account, &memory, &header.kid)?;
        if approve_key
            && (!changed_key
                || !matches!(&*account.state.read().await, State::KeyChange(kid) if kid == &header.kid))
        {
            return Err(changed().into());
        }
        let seen = if changed_key { 0 } else { memory.seen };
        let task = move || unlock_with(&header, seen, &input).map(|unlocked| (unlocked, header));
        let ((keys, way), header) = blocking(task).await?;
        if changed_key && !approve_key {
            self.set_state(&account, State::KeyChange(header.kid)).await;
            return Err(DomainError::business_rule(
                "The encryption key differs from the one this device remembers.",
                "ENCRYPTION_KEY_CHANGED",
            )
            .into());
        }
        let ring = self.ring(account.user, keys, &retired)?;
        if changed_key {
            self.accept_new_books(&account, &ring, &mut memory).await?;
        }
        if let Err(error) = account.client.used(&way).await {
            tracing::warn!(error = %error, "device.encryption.used.failed");
        }
        memory.seen = header.epoch;
        self.open(&account, ring, memory).await
    }

    /// After confirmed re-encryption, use a fresh copy only if the previous books are fully sent.
    async fn accept_new_books(
        &self,
        account: &Account,
        ring: &Ring,
        memory: &mut Memory,
    ) -> Answer<()> {
        let path = self.database(account.user);
        let Some(sealed) = memory
            .store
            .as_ref()
            .filter(|sealed| !ring.has(&sealed.kid))
        else {
            return Ok(());
        };
        if path.try_exists().map_err(folder_failed)? {
            let keys = self.held(account).await.ok_or_else(store_key_missing)?;
            let local = Ring::new(keys, &[]);
            let key: String = local.open_here(account.user.uuid(), sealed)?;
            let key = base64url::decode(&key)
                .and_then(|key| StoreKey::try_from(key).ok())
                .ok_or_else(store_key_missing)?;
            let user = account.user;
            let store = blocking(move || {
                Store::open(&path, &key, user)
                    .map_err(|error| error.domain("device.store.open.failed"))
            })
            .await?;
            if store.standing(&local.kid()).await?.changed > 0 {
                return Err(DomainError::business_rule(
                    "This device has unsent changes. Preserve them before using another key.",
                    "LOCAL_CHANGES_UNSENT",
                )
                .into());
            }
            drop(store);
            self.remove_database(account.user)?;
        }
        memory.store = None;
        memory.program = None;
        Ok(())
    }

    /// The person says that the server is right about encryption being off.
    pub async fn believe_off(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Answer<()> {
        let account = self.account(server, token).await?;
        let _turn = self.turn.lock().await;
        if !matches!(&*account.state.read().await, State::Unproven) {
            return Err(changed().into());
        }
        self.forget(account.user)?;
        self.look(&account, false).await
    }

    /// Encryption is off, so the server may be believed again.
    fn forget(&self, user: UserId) -> Answer<()> {
        self.delete_books(user, &Memory::default())?;
        let mut names = self.names().read().map_err(folder_failed)?;
        let current = names.current.clone();
        names
            .encrypted
            .retain(|name| Some(name) != current.as_ref());
        names
            .key_ids
            .retain(|(name, _)| Some(name) != current.as_ref());
        self.settled(user).remove().map_err(folder_failed)?;
        Ok(self.names().write(&names).map_err(folder_failed)?)
    }

    /// Deletes the key and the books, and leaves `memory`.
    fn delete_books(&self, user: UserId, memory: &Memory) -> Answer<()> {
        let before = self.memory(user).read().map_err(folder_failed)?;
        let may_have_key = before
            .has_persisted_key
            .unwrap_or(before.is_new || before.store.is_some());
        if !self.secrets.delete(&user.to_string()) && may_have_key {
            return Err(DomainError::business_rule(
                "The device could not remove the key from the system secret store. Try again.",
                "LOCAL_KEY_DELETE_FAILED",
            )
            .into());
        }
        self.remove_database(user)?;
        let files = std::fs::read_dir(&self.folder).map_err(folder_failed)?;
        let prefix = format!("{user}.");
        for entry in files {
            let entry = entry.map_err(folder_failed)?;
            let name = entry.file_name();
            if name.to_str().is_some_and(|name| {
                name.starts_with(&prefix)
                    && (name.ends_with(".retired.json") || name.ends_with(".retired.part"))
            }) {
                std::fs::remove_file(entry.path()).map_err(folder_failed)?;
            }
        }
        Ok(self.memory(user).write(memory).map_err(folder_failed)?)
    }

    /// Replaces the key. The sync seals everything again.
    pub async fn replace_key(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
        input: NewKeyRequest,
    ) -> Answer<()> {
        let (account, open) = self.opened(server, token).await?;
        let _turn = self.turn.lock().await;
        if !open.sync.is_ready().await? {
            return Err(changed().into());
        }
        let vault = account.client.vault().await?.ok_or_else(changed)?;
        let mut memory = self.memory(account.user).read().map_err(folder_failed)?;
        let (keys, slots) = new_keys(input).await?;
        let old = &open.sync.ring.current;
        let seen = Some(memory.seen);
        let rotated = keys.rotate(&mut OsRandom, old, &vault.header, slots, seen, None);
        let (rotation, header) = rotated.map_err(|error| refused(&error))?;
        let ring = open.sync.ring.replaced(keys);
        self.retired(account.user, &ring.kid())
            .write(&Some(ring.seal_retired(account.user.uuid())?))
            .map_err(folder_failed)?;
        for task in &open.tasks {
            task.abort();
        }
        self.set_state(&account, State::Unknown).await;
        account.client.rotate(&rotation).await?;
        memory.seen = header.epoch;
        drop(open);
        self.open(&account, ring, memory).await
    }

    /// Adds a way to unlock, or puts it in the place of the one of its kind.
    pub async fn add_way(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
        input: UnlockRequest,
    ) -> Answer<()> {
        let (account, open) = self.opened(server, token).await?;
        let _turn = self.turn.lock().await;
        let vault = account.client.vault().await?.ok_or_else(changed)?;
        let keys = open.sync.ring.current.clone();
        let mut memory = self.memory(account.user).read().map_err(folder_failed)?;
        let seen = Some(memory.seen);
        let task = move || {
            let kind = slot_kind(input.kind);
            let known = vault.header.slots.iter().find(|slot| slot.kind == kind);
            let id = known.map_or_else(|| new_id(&mut OsRandom), |slot| slot.id.clone());
            let slot = make_slot(&keys, &id, input.kind, &input.secret)?;
            let change = keys.change(&vault.header, seen);
            let change = if known.is_some() {
                change.replace(slot)
            } else {
                change.insert(slot)
            };
            change.finish().map_err(|error| refused(&error))
        };
        let (change, header) = blocking(task).await?;
        account.client.change(&change).await?;
        memory.seen = header.epoch;
        Ok(self
            .memory(account.user)
            .write(&memory)
            .map_err(folder_failed)?)
    }

    pub async fn remove_way(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
        id: &str,
    ) -> Answer<()> {
        let (account, open) = self.opened(server, token).await?;
        let _turn = self.turn.lock().await;
        let vault = account.client.vault().await?.ok_or_else(changed)?;
        let slots = &vault.header.slots;
        let is_recovery = slots
            .iter()
            .any(|slot| slot.id == id && slot.kind == SlotKind::RecoveryKey);
        if is_recovery {
            return Err(DomainError::business_rule(
                "An encrypted account needs its recovery key. Make a new one instead.",
                "RECOVERY_KEY_NEEDED",
            )
            .into());
        }
        let mut memory = self.memory(account.user).read().map_err(folder_failed)?;
        let keys = &open.sync.ring.current;
        let change = keys.change(&vault.header, Some(memory.seen)).remove(id);
        let (change, header) = change.finish().map_err(|error| refused(&error))?;
        account.client.change(&change).await?;
        memory.seen = header.epoch;
        Ok(self
            .memory(account.user)
            .write(&memory)
            .map_err(folder_failed)?)
    }

    /// Keeps the server's answer to who is signed in, for a start without the server.
    pub async fn keep_person(&self, answer: Vec<u8>) {
        if let Some(open) = self.current().await
            && let Ok(answer) = String::from_utf8(answer)
            && let Err(error) = open.sync.store.set_note(PERSON, answer).await
        {
            tracing::warn!(error = %error, "device.person.keep.failed");
        }
    }

    pub async fn person(self: &Arc<Self>, server: &Url, token: &HeaderValue) -> Option<String> {
        self.account(server, token).await.ok()?;
        let open = self.current().await?;
        open.sync.store.note(PERSON).await.ok()?
    }

    async fn current(&self) -> Option<Arc<Open>> {
        let account = self.account.read().await.clone()?;
        match &*account.state.read().await {
            State::Open(open) => Some(Arc::clone(open)),
            _ => None,
        }
    }

    /// The access of a program on this computer.
    pub async fn program(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
    ) -> Answer<Option<DeviceProgram>> {
        let (account, open) = self.opened(server, token).await?;
        let memory = self.memory(account.user).read().map_err(folder_failed)?;
        let Some(sealed) = memory.program else {
            return Ok(None);
        };
        let programs = open.programs.lock().await;
        let listener = match programs.as_ref() {
            Some(Ok(listener)) => listener,
            Some(Err(error)) => return Err(DeviceError::ProgramsUnavailable(error.clone())),
            None => return Err(changed().into()),
        };
        let pass: Pass = open.sync.ring.open_here(account.user.uuid(), &sealed)?;
        Ok(Some(DeviceProgram {
            access: pass.access,
            url: listener.url()?,
            token: pass.token,
        }))
    }

    /// Lets a program in with a new token, or none any more.
    pub async fn set_program(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
        access: Option<ProgramAccess>,
    ) -> Answer<()> {
        // Any app on a phone could reach the address, and none of them starts programs.
        if cfg!(target_os = "android") && access.is_some() {
            let reason = "only on a computer".to_owned();
            return Err(DeviceError::ProgramsUnavailable(reason));
        }
        let (account, open) = self.opened(server, token).await?;
        let _turn = self.turn.lock().await;
        if !matches!(&*account.state.read().await, State::Open(current) if Arc::ptr_eq(current, &open))
        {
            return Err(changed().into());
        }
        let pass = access.map(Pass::new);
        let mut memory = self.memory(account.user).read().map_err(folder_failed)?;
        let seal = |pass| open.sync.ring.seal_here(account.user.uuid(), pass);
        memory.program = pass.as_ref().map(seal).transpose()?;
        self.memory(account.user)
            .write(&memory)
            .map_err(folder_failed)?;
        let mut programs = open.programs.lock().await;
        if let Some(Ok(listener)) = programs.take() {
            listener.stop().await;
        }
        if let Some(pass) = pass {
            let listener =
                Listener::start(&self.folder, pass, open.sync.clone(), open.books.clone())
                    .map_err(|error| error.to_string());
            let problem = listener.as_ref().err().cloned();
            *programs = Some(listener);
            if let Some(problem) = problem {
                return Err(DeviceError::ProgramsUnavailable(problem));
            }
        }
        Ok(())
    }

    async fn opened(
        self: &Arc<Self>,
        server: &Url,
        token: &HeaderValue,
    ) -> Answer<(Arc<Account>, Arc<Open>)> {
        let account = self.account(server, token).await?;
        let State::Open(open) = account.state.read().await.clone() else {
            return Err(DomainError::business_rule(
                "Unlock the account first.",
                "ENCRYPTION_LOCKED",
            )
            .into());
        };
        Ok((account, open))
    }

    /// Deletes the last account when signing out and all saved accounts when changing server.
    pub async fn sign_out(&self, all: bool, discard: bool) -> Answer<()> {
        let _turn = self.turn.lock().await;
        let account = self.account.read().await.clone();
        let _books = match &account {
            Some(account) => Some(account.books.write().await),
            None => None,
        };
        let last = self.last().read().map_err(folder_failed)?;
        let mut users = BTreeSet::new();
        if let Some(account) = &account {
            users.insert(account.user.uuid());
        } else if !last.is_nil() {
            users.insert(last);
        }
        if all {
            for entry in std::fs::read_dir(&self.folder).map_err(folder_failed)? {
                let entry = entry.map_err(folder_failed)?;
                let name = entry.file_name();
                if let Some((id, _)) = name.to_str().and_then(|name| name.split_once('.'))
                    && let Ok(user) = id.parse::<Uuid>()
                {
                    users.insert(user);
                }
            }
        }
        let mut kept = Vec::new();
        for user in users.into_iter().map(UserId::new) {
            let before = self.memory(user).read().map_err(folder_failed)?;
            if !discard
                && self
                    .may_have_unsent(user, &before, account.as_deref())
                    .await
            {
                return Err(DomainError::business_rule(
                    "This device may have unsent changes. Confirm that you want to delete its books.",
                    "LOCAL_CHANGES_UNSENT",
                )
                .into());
            }
            // Keep the trust history so a later sign-in still checks encryption and the key ID.
            let memory = Memory {
                seen: before.seen,
                key_id: before
                    .key_id
                    .or_else(|| before.store.map(|store| store.kid)),
                ..Memory::default()
            };
            kept.push((user, memory));
        }
        if let Some(account) = self.account.write().await.take() {
            self.set_state(&account, State::Unknown).await;
        }
        for (user, memory) in kept {
            self.delete_books(user, &memory)?;
        }
        self.last().remove().map_err(folder_failed)?;
        Ok(())
    }

    async fn may_have_unsent(
        &self,
        user: UserId,
        memory: &Memory,
        account: Option<&Account>,
    ) -> bool {
        if let Some(account) = account.filter(|account| account.user == user)
            && let State::Open(open) = &*account.state.read().await
        {
            return open
                .sync
                .store
                .standing(&open.sync.ring.kid())
                .await
                .map_or(true, |standing| standing.changed > 0);
        }
        let path = self.database(user);
        if !path.try_exists().unwrap_or(true) {
            return false;
        }
        let Some(sealed) = memory.store.as_ref() else {
            return true;
        };
        let Some(keys) = self
            .remembered(user)
            .and_then(|value| Keys::import(&value.keys).ok())
        else {
            return true;
        };
        let Ok(ring) = self.ring(user, keys, &[]) else {
            return true;
        };
        let Ok(key) = ring.open_here::<String>(user.uuid(), sealed) else {
            return true;
        };
        let Some(key) = base64url::decode(&key).and_then(|key| StoreKey::try_from(key).ok()) else {
            return true;
        };
        let store = blocking(move || {
            Store::open(&path, &key, user).map_err(|error| error.domain("device.store.open.failed"))
        })
        .await;
        let Ok(store) = store else { return true };
        store
            .standing(&ring.kid())
            .await
            .map_or(true, |standing| standing.changed > 0)
    }
}

pub fn token(request: &Request<Bytes>) -> Option<HeaderValue> {
    let token = request.headers().get(axum::http::header::AUTHORIZATION);
    token.cloned()
}

/// The books of the device under the paths of the server.
fn routes(books: Books) -> Router {
    let (shared, _) = networthdb_routes::shared()
        .merge(networthdb_routes::personal())
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .split_for_parts();
    let (backup, _) = networthdb_routes::exports()
        .merge(networthdb_routes::restores())
        .split_for_parts();
    Router::new()
        .nest("/api/v1/backup", backup)
        .nest("/api/v1", shared)
        .method_not_allowed_fallback(method_not_allowed)
        .fallback(not_found)
        .with_state(books)
}

fn random_key() -> StoreKey {
    // The generator of the vault, which has the size of the key.
    *RecoveryKey::generate(&mut OsRandom).bytes()
}

/// A new key with its ways to unlock. The recovery key is always one of them.
async fn new_keys(input: NewKeyRequest) -> DomainResult<(Keys, Vec<Slot>)> {
    blocking(move || {
        let keys = Keys::generate(&mut OsRandom);
        let ways = [
            (UnlockWayKind::RecoveryKey, Some(input.recovery_key)),
            (UnlockWayKind::Password, input.export_key),
            (UnlockWayKind::Passphrase, input.passphrase),
        ];
        let mut slots = Vec::new();
        for (kind, secret) in ways {
            if let Some(secret) = secret {
                let id = new_id(&mut OsRandom);
                slots.push(make_slot(&keys, &id, kind, &secret)?);
            }
        }
        Ok((keys, slots))
    })
    .await
}

fn make_slot(keys: &Keys, id: &str, kind: UnlockWayKind, secret: &str) -> DomainResult<Slot> {
    let random = &mut OsRandom;
    let slot = match kind {
        UnlockWayKind::RecoveryKey => RecoveryKey::parse(secret)
            .and_then(|secret| keys.recovery(random, id, "Recovery Key", &secret)),
        UnlockWayKind::Password => {
            let secret = base64url::decode(secret).unwrap_or_default();
            keys.password(random, id, "Sign-In Password", &secret)
        }
        UnlockWayKind::Passphrase => keys.passphrase(random, id, "Passphrase", secret),
    };
    slot.map_err(|error| refused(&error))
}

fn unlock_with(header: &Header, seen: i64, input: &UnlockRequest) -> DomainResult<(Keys, String)> {
    let kind = slot_kind(input.kind);
    let slot = header.slots.iter().find(|slot| slot.kind == kind);
    let slot = slot.ok_or_else(|| {
        DomainError::business_rule(
            "The account cannot be unlocked this way.",
            "UNLOCK_WAY_MISSING",
        )
    })?;
    let open = |secret: &Secret<'_>| vault::unlock(header, &slot.id, secret, Some(seen));
    let keys = match input.kind {
        UnlockWayKind::RecoveryKey => {
            RecoveryKey::parse(&input.secret).and_then(|key| open(&Secret::RecoveryKey(&key)))
        }
        UnlockWayKind::Password => {
            let secret = base64url::decode(&input.secret).unwrap_or_default();
            open(&Secret::Password(&secret))
        }
        UnlockWayKind::Passphrase => open(&Secret::Passphrase(&input.secret)),
    };
    let keys = keys.map_err(|error| refused(&error))?;
    Ok((keys, slot.id.clone()))
}

fn slot_kind(kind: UnlockWayKind) -> SlotKind {
    match kind {
        UnlockWayKind::Password => SlotKind::Password,
        UnlockWayKind::Passphrase => SlotKind::Passphrase,
        UnlockWayKind::RecoveryKey => SlotKind::RecoveryKey,
    }
}

fn list_ways(vault: &Vault) -> Vec<UnlockWay> {
    let ways = vault.header.slots.iter().filter_map(|slot| {
        let kind = match slot.kind {
            SlotKind::Password => UnlockWayKind::Password,
            SlotKind::Passphrase => UnlockWayKind::Passphrase,
            SlotKind::RecoveryKey => UnlockWayKind::RecoveryKey,
            // No app can use the others yet.
            _ => return None,
        };
        Some(UnlockWay {
            id: slot.id.clone(),
            kind,
            label: slot.label.clone(),
            is_stale: vault.stale.contains(&slot.id),
        })
    });
    ways.collect()
}

fn refused(error: &VaultError) -> DomainError {
    DomainError::business_rule(error.to_string(), "VAULT_REFUSED")
}

fn changed() -> DomainError {
    DomainError::business_rule(
        "Encryption changed in the meantime. Load it again.",
        "ENCRYPTION_PHASE",
    )
}

fn folder_failed(error: std::io::Error) -> DomainError {
    DomainError::internal("device.folder.failed", error)
}

fn store_key_missing() -> DomainError {
    DomainError::business_rule(
        "The key to open the books on this device is unavailable.",
        "LOCAL_STORE_KEY_MISSING",
    )
}

fn store_damaged() -> DomainError {
    DomainError::business_rule(
        "The books on this device could not be read.",
        "LOCAL_STORE_DAMAGED",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use tempfile::TempDir;

    use crate::secrets::MemoryStore;

    fn device() -> (TempDir, Arc<Encryption>, Arc<Account>) {
        let folder = TempDir::new().expect("a temporary device folder");
        let remote = Arc::new(Remote::new("NetworthDB Test").expect("an HTTP client"));
        let encryption = Encryption::new(
            Arc::clone(&remote),
            Arc::new(MemoryStore::default()),
            folder.path().to_owned(),
            None,
        )
        .expect("an encryption service");
        let account = Account {
            user: UserId::new(Uuid::new_v4()),
            client: Client::new(
                remote,
                Url::parse("http://127.0.0.1:1").expect("an address"),
                HeaderValue::from_static("Bearer test"),
            ),
            state: RwLock::new(State::Locked),
            books: RwLock::default(),
        };
        (folder, Arc::new(encryption), Arc::new(account))
    }

    #[test]
    fn keeps_the_key_id_for_both_the_account_and_sign_in_name() {
        let (_folder, encryption, account) = device();
        let server = &account.client.server;
        encryption
            .sign_in(server, Some(" Alice "))
            .expect("a sign-in name");
        let memory = Memory {
            seen: 4,
            key_id: Some("latest".to_owned()),
            ..Memory::default()
        };
        encryption
            .keep_encrypted(&account, &memory)
            .expect("keep the account history");
        encryption
            .pin_name(&account, "latest")
            .expect("pin the latest key");
        assert!(
            encryption
                .is_current_key(&account, &memory, "latest")
                .expect("account matches")
        );
        assert!(
            !encryption
                .is_current_key(&account, &memory, "previous")
                .expect("reject previous")
        );

        let other_id = Account {
            user: UserId::new(Uuid::new_v4()),
            client: account.client.clone(),
            state: RwLock::new(State::Locked),
            books: RwLock::default(),
        };
        let other_memory = Memory::default();
        assert!(
            encryption
                .is_current_key(&other_id, &other_memory, "latest")
                .expect("name matches")
        );
        assert!(
            !encryption
                .is_current_key(&other_id, &other_memory, "previous")
                .expect("name rejects previous")
        );
    }

    #[tokio::test]
    async fn keeps_books_when_open_fails() {
        let (_folder, encryption, account) = device();
        let ring = Ring::new(Keys::generate(&mut OsRandom), &[]);
        let path = encryption.database(account.user);
        let key = random_key();
        let store = Store::open(&path, &key, account.user).expect("the existing books");
        store.use_key(&ring.kid()).await.expect("the current key");
        let tag = networthdb_core::domains::taxonomy::entities::Tag::new(
            account.user,
            "An unsent tag",
            jiff::Timestamp::now(),
        )
        .expect("a local tag");
        store
            .repositories()
            .taxonomy
            .insert_tag(&tag)
            .await
            .expect("unsent change");
        drop(store);

        // Keep the database intact but temporarily prevent SQLite from opening its journal.
        let [_, wal, _] = Store::files(&path);
        let saved_wal = wal.with_extension("saved-wal");
        let journal_saved = wal.exists();
        if journal_saved {
            std::fs::rename(&wal, &saved_wal).expect("save the current journal");
        }
        std::fs::create_dir(&wal).expect("a temporary journal obstruction");
        let memory = Memory {
            store: Some(
                ring.seal_here(account.user.uuid(), &base64url::encode(&key))
                    .expect("a sealed database key"),
            ),
            ..Memory::default()
        };
        assert!(
            encryption
                .open(&account, ring.clone(), memory.clone())
                .await
                .is_err()
        );
        assert!(path.is_file());
        assert!(matches!(&*account.state.read().await, State::Unknown));

        std::fs::remove_dir(&wal).expect("remove the temporary journal obstruction");
        if journal_saved {
            std::fs::rename(saved_wal, wal).expect("restore the current journal");
        }
        encryption
            .open(&account, ring, memory)
            .await
            .expect("retry opens the books");
        let state = account.state.read().await;
        let State::Open(open) = &*state else {
            panic!("books are open");
        };
        let tags = open
            .sync
            .store
            .repositories()
            .taxonomy
            .tags(account.user)
            .await
            .expect("saved tags");
        assert_eq!(tags, [tag]);
        let standing = open
            .sync
            .store
            .standing(&open.sync.ring.kid())
            .await
            .expect("local standing");
        assert_eq!(standing.changed, 1);
    }

    #[tokio::test]
    async fn damaged_books_are_replaced_only_after_confirmation() {
        let (_folder, encryption, account) = device();
        let ring = Ring::new(Keys::generate(&mut OsRandom), &[]);
        let path = encryption.database(account.user);
        let damaged = vec![b'x'; 4096];
        std::fs::write(&path, &damaged).expect("write unreadable contents");
        let key = random_key();
        let memory = Memory {
            store: Some(
                ring.seal_here(account.user.uuid(), &base64url::encode(&key))
                    .expect("a sealed database key"),
            ),
            ..Memory::default()
        };
        assert!(
            encryption
                .open(&account, ring.clone(), memory.clone())
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).expect("books remain"), damaged);
        assert!(matches!(&*account.state.read().await, State::Damaged));
        *encryption.account.write().await = Some(Arc::clone(&account));
        encryption
            .reload_books(&account.client.server, &account.client.token())
            .await
            .expect("reload after confirmation");
        encryption
            .open(&account, ring, memory)
            .await
            .expect("open replacement");
        assert!(matches!(&*account.state.read().await, State::Open(_)));
    }

    #[tokio::test]
    async fn rotation_reopens_existing_books_without_server_keys() {
        let (_folder, encryption, account) = device();
        let old = Ring::new(Keys::generate(&mut OsRandom), &[]);
        let key = random_key();
        let database = encryption.database(account.user);
        let store = Store::open(&database, &key, account.user).expect("existing books");
        let tag = networthdb_core::domains::taxonomy::entities::Tag::new(
            account.user,
            "An unsent tag",
            jiff::Timestamp::now(),
        )
        .expect("a local tag");
        store
            .repositories()
            .taxonomy
            .insert_tag(&tag)
            .await
            .expect("unsent change");
        store.set_task(Some(Task::Start)).await.expect("saved work");
        drop(store);
        let memory = Memory {
            key_id: Some(old.kid()),
            store: Some(
                old.seal_here(account.user.uuid(), &base64url::encode(&key))
                    .expect("a sealed database key"),
            ),
            ..Memory::default()
        };
        let next = Keys::generate(&mut OsRandom);
        let rotation = old.replaced(next.clone());
        let sealed = rotation
            .seal_retired(account.user.uuid())
            .expect("seal the old key");
        encryption
            .retired(account.user, &rotation.kid())
            .write(&Some(sealed))
            .expect("store the old key");
        // After restart the server is absent and only the new key is remembered.
        let restored = encryption
            .ring(account.user, next, &[])
            .expect("read the local key history");
        assert!(
            encryption
                .pins_match(&account, &memory, |kid| restored.has(kid))
                .expect("key continuity")
        );
        encryption
            .open(&account, restored, memory)
            .await
            .expect("reopen the existing books");
        let state = account.state.read().await;
        let State::Open(open) = &*state else {
            panic!("books are open")
        };
        assert_eq!(
            open.sync.store.task().await.expect("read saved work"),
            Some(Task::Start)
        );
        let tags = open
            .sync
            .store
            .repositories()
            .taxonomy
            .tags(account.user)
            .await
            .expect("saved tags");
        assert_eq!(tags.first().map(|saved| saved.id), Some(tag.id));
        let standing = open
            .sync
            .store
            .standing(&open.sync.ring.kid())
            .await
            .expect("local standing");
        assert_eq!(standing.changed, 1);
    }

    fn save_books(encryption: &Encryption, user: UserId, remember_key: bool) {
        let ring = Ring::new(Keys::generate(&mut OsRandom), &[]);
        let key = random_key();
        Store::open(&encryption.database(user), &key, user).expect("a local database");
        let memory = Memory {
            seen: 1,
            key_id: Some(ring.kid()),
            store: Some(
                ring.seal_here(user.uuid(), &base64url::encode(&key))
                    .expect("sealed key"),
            ),
            ..Memory::default()
        };
        encryption.memory(user).write(&memory).expect("saved books");
        if remember_key {
            encryption.remember(
                user,
                &ring.current,
                &HeaderValue::from_static("Bearer expired"),
            );
        }
    }

    #[tokio::test]
    async fn signs_out_the_last_account_even_when_no_session_loaded() {
        let (_folder, encryption, account) = device();
        save_books(&encryption, account.user, true);
        encryption
            .last()
            .write(&account.user.uuid())
            .expect("last account");
        assert!(encryption.remembered(account.user).is_some());

        encryption
            .sign_out(false, false)
            .await
            .expect("local sign-out");
        assert!(!encryption.database(account.user).exists());
        assert!(encryption.remembered(account.user).is_none());
        let remembered = encryption.memory(account.user).read().expect("memory");
        assert_eq!(remembered.seen, 1);
        assert!(remembered.key_id.is_some());
        assert!(remembered.store.is_none());
    }

    #[tokio::test]
    async fn changing_server_checks_each_saved_account_before_deleting() {
        let (_folder, encryption, account) = device();
        let other_user = UserId::new(Uuid::new_v4());
        save_books(&encryption, account.user, true);
        save_books(&encryption, other_user, false);
        encryption
            .last()
            .write(&account.user.uuid())
            .expect("last account");

        assert!(encryption.sign_out(true, false).await.is_err());
        assert!(encryption.database(account.user).exists());
        assert!(encryption.database(other_user).exists());
        encryption
            .sign_out(true, true)
            .await
            .expect("confirmed change of server");
        assert!(!encryption.database(account.user).exists());
        assert!(!encryption.database(other_user).exists());
        assert!(encryption.remembered(account.user).is_none());
    }
}
