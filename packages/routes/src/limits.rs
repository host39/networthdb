use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use networthdb_core::UserId;

/// One operation of a kind per user. Dropping the operation releases its slot.
pub(crate) struct UserSlots(LazyLock<Mutex<HashSet<UserId>>>);

impl UserSlots {
    pub(crate) const fn new() -> Self {
        Self(LazyLock::new(|| Mutex::new(HashSet::new())))
    }

    pub(crate) fn take(&self, user: UserId) -> Option<UserSlot<'_>> {
        let mut users = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        users.insert(user).then(|| UserSlot { slots: self, user })
    }
}

pub(crate) struct UserSlot<'a> {
    slots: &'a UserSlots,
    user: UserId,
}

impl Drop for UserSlot<'_> {
    fn drop(&mut self) {
        let mut users = self.slots.0.lock().unwrap_or_else(PoisonError::into_inner);
        users.remove(&self.user);
    }
}
