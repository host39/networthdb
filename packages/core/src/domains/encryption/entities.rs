use uuid::Uuid;

use crate::shared::errors::DomainError;

/// The kind of a sealed record. The server needs it only to tell that none is missing.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RecordKind {
    Account = 1,
    Category = 2,
    Tag = 3,
    Import = 4,
    Transaction = 5,
    RuleGroup = 6,
    Rule = 7,
    Statement = 8,
    MailSource = 9,
    Settings = 10,
}

impl RecordKind {
    pub const ALL: [Self; 10] = [
        Self::Account,
        Self::Category,
        Self::Tag,
        Self::Import,
        Self::Transaction,
        Self::RuleGroup,
        Self::Rule,
        Self::Statement,
        Self::MailSource,
        Self::Settings,
    ];

    /// The name that is sealed with a record, so that it opens as no other kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Category => "category",
            Self::Tag => "tag",
            Self::Import => "import",
            Self::Transaction => "transaction",
            Self::RuleGroup => "rule-group",
            Self::Rule => "rule",
            Self::Statement => "statement",
            Self::MailSource => "mail-source",
            Self::Settings => "settings",
        }
    }

    pub fn from_number(number: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| *kind as i64 == number)
    }
}

/// Where an account is on the way between plaintext and ciphertext.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// A device seals the records. The plaintext is still complete and does not change.
    Sealing,
    /// Only sealed records are left.
    Sealed,
    /// A device brings the plaintext back. The sealed records are complete and do not change.
    Opening,
    /// The plaintext is back, and only the key is left to delete.
    Opened,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sealing => "sealing",
            Self::Sealed => "sealed",
            Self::Opening => "opening",
            Self::Opened => "opened",
        }
    }
}

impl std::str::FromStr for Phase {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        [Self::Sealing, Self::Sealed, Self::Opening, Self::Opened]
            .into_iter()
            .find(|phase| phase.as_str() == text)
            .ok_or_else(|| text.to_owned())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SealedState {
    pub phase: Phase,
    /// The version of the last change. Every change of a record takes the next one.
    pub version: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SealedRecord {
    pub version: i64,
    pub kind: i16,
    pub id: Uuid,
    /// Which key it is sealed with.
    pub kid: String,
    pub sealed: Vec<u8>,
}

/// A record as a device wants it stored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SealedChange {
    /// The version the device knows, 0 for none. Another one on the server refuses the change.
    pub base: i64,
    pub kind: i16,
    pub id: Uuid,
    pub kid: String,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SealedFile {
    pub kid: String,
    pub sealed: Vec<u8>,
}

/// The account is in another phase than the request needs.
pub fn wrong_phase() -> DomainError {
    DomainError::business_rule(
        "Encryption was changed on another device. Load it again and retry.",
        "ENCRYPTION_PHASE",
    )
}
