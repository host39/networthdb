//! The key of an account and the ones it replaced. All cryptography is RSAuth's.

use networthdb_core::domains::encryption::entities::RecordKind;
use networthdb_core::{DomainError, DomainResult};
use rsauth::vault::{Envelope, Keys, OsRandom, RetiredKey, VaultError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

const RECORD: &str = "networthdb/record/v1";
const FILE: &str = "networthdb/file/v1";
const DEVICE: &str = "networthdb/device/v1";
const RETIRED: &str = "networthdb/device-retired/v1";
/// More than anyone replaces.
const MOST_RETIRED: usize = 1000;

#[derive(Clone)]
pub struct Ring {
    pub current: Keys,
    /// Until everything is sealed with the current one, the others open the rest.
    old: Vec<Keys>,
}

impl Ring {
    pub fn new(current: Keys, retired: &[RetiredKey]) -> Self {
        let mut old: Vec<Keys> = Vec::new();
        while old.len() < MOST_RETIRED {
            let last = old.last().unwrap_or(&current);
            let kid = last.kid().to_string();
            let before = retired
                .iter()
                .find(|retired| retired.next_kid.as_deref() == Some(kid.as_str()));
            let Some(keys) = before.and_then(|retired| last.open_retired(retired).ok()) else {
                break;
            };
            old.push(keys);
        }
        Self { current, old }
    }

    pub fn kid(&self) -> String {
        self.current.kid().to_string()
    }

    /// Retains every local key still needed while changing the current one.
    pub fn replaced(&self, current: Keys) -> Self {
        let old = std::iter::once(&self.current)
            .chain(&self.old)
            .cloned()
            .collect();
        Self { current, old }
    }

    pub fn seal_retired(&self, user: Uuid) -> DomainResult<Envelope> {
        let old: Vec<_> = self
            .old
            .iter()
            .map(|keys| keys.export().to_string())
            .collect();
        self.current
            .seal_value(&mut OsRandom, RETIRED, "keys", &user.to_string(), &old)
            .map_err(|error| damaged(&error))
    }

    pub fn restore_retired(&mut self, user: Uuid, sealed: &Envelope) -> DomainResult<()> {
        let old: Vec<String> = self
            .current
            .open_value(RETIRED, "keys", &user.to_string(), sealed)
            .map_err(|error| damaged(&error))?;
        for key in old {
            let keys = Keys::import(&key).map_err(|error| damaged(&error))?;
            if !self.has(&keys.kid().to_string()) {
                self.old.push(keys);
            }
        }
        Ok(())
    }

    /// Whether this is the current key or one that it replaced.
    pub fn has(&self, kid: &str) -> bool {
        self.keys(kid).is_ok()
    }

    /// Everything has the current key. Whoever found an old one cannot make records any more.
    pub fn retire(&mut self) {
        self.old.clear();
    }

    fn keys(&self, kid: &str) -> DomainResult<&Keys> {
        let mut all = std::iter::once(&self.current).chain(&self.old);
        all.find(|keys| keys.kid().to_string() == kid)
            .ok_or_else(|| damaged(&VaultError::OtherKey))
    }

    pub fn seal(
        &self,
        kind: RecordKind,
        id: Uuid,
        value: &impl Serialize,
    ) -> DomainResult<Envelope> {
        let id = id.to_string();
        self.current
            .seal_value(&mut OsRandom, RECORD, kind.as_str(), &id, value)
            .map_err(|error| damaged(&error))
    }

    pub fn open<T: DeserializeOwned>(
        &self,
        kind: RecordKind,
        id: Uuid,
        envelope: &Envelope,
    ) -> DomainResult<T> {
        self.keys(&envelope.kid)?
            .open_value(RECORD, kind.as_str(), &id.to_string(), envelope)
            .map_err(|error| damaged(&error))
    }

    pub fn seal_file(&self, id: Uuid, content: &[u8]) -> DomainResult<Vec<u8>> {
        self.current
            .seal_file(&mut OsRandom, FILE, &id.to_string(), content)
            .map_err(|error| damaged(&error))
    }

    pub fn open_file(&self, kid: &str, id: Uuid, sealed: &[u8]) -> DomainResult<Vec<u8>> {
        let opened = self.keys(kid)?.open_file(FILE, &id.to_string(), sealed);
        opened
            .map(|content| content.to_vec())
            .map_err(|error| damaged(&error))
    }

    /// Seals what only this device keeps for the account `user`.
    pub fn seal_here(&self, user: Uuid, value: &impl Serialize) -> DomainResult<Envelope> {
        self.current
            .seal_value(&mut OsRandom, DEVICE, "store", &user.to_string(), value)
            .map_err(|error| damaged(&error))
    }

    pub fn open_here<T: DeserializeOwned>(
        &self,
        user: Uuid,
        envelope: &Envelope,
    ) -> DomainResult<T> {
        self.keys(&envelope.kid)?
            .open_value(DEVICE, "store", &user.to_string(), envelope)
            .map_err(|error| damaged(&error))
    }
}

fn damaged(error: &VaultError) -> DomainError {
    DomainError::business_rule(error.to_string(), "ENCRYPTION_DAMAGED")
}
