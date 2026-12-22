use std::fmt;

use uuid::Uuid;

/// The owner of a record: an RSAuth account. A type of its own, so it is never swapped with
/// another id.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct UserId(Uuid);

impl UserId {
    pub const fn new(id: Uuid) -> Self {
        Self(id)
    }

    /// The owner of a record in a backup, until it gets the one who restores it. No account has
    /// this id, so a record that keeps it cannot be stored.
    pub(crate) fn missing() -> Self {
        Self(Uuid::nil())
    }

    pub fn uuid(self) -> Uuid {
        self.0
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
