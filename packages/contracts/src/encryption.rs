use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

/// How far the way between plaintext and ciphertext is.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum EncryptionPhase {
    /// An app encrypts the records. The server still has all of them in plaintext.
    Sealing,
    /// The server has only encrypted records.
    Sealed,
    /// An app brings the plaintext back. The encrypted records are complete.
    Opening,
    /// The plaintext is back, and only the key is left to delete.
    Opened,
}

/// End-to-end encryption of the caller's account.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EncryptionStatus {
    /// The id of the account's key. With one, only the apps can read the records.
    pub kid: Option<String>,
    pub phase: Option<EncryptionPhase>,
    /// The version of the last change of an encrypted record.
    pub version: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedRecord {
    pub version: i64,
    pub kind: i16,
    pub id: String,
    pub kid: String,
    /// base64url
    pub sealed: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedChange {
    /// The version of the record that the change was made from, 0 for a new record.
    pub base: i64,
    pub kind: i16,
    pub id: String,
    pub kid: String,
    /// base64url
    pub sealed: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WriteSealedRequest {
    /// At most 2000, each record once.
    pub changes: Vec<SealedChange>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WrittenSealed {
    /// The new version of each change, or `null` where another device was faster.
    pub versions: Vec<Option<i64>>,
}

/// The mail sources with their passwords, on the way between server and app. No backup has them.
#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlainSources {
    #[schema(value_type = Vec<Object>)]
    pub sources: Vec<Value>,
}

impl std::fmt::Debug for PlainSources {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("PlainSources([redacted])")
    }
}
