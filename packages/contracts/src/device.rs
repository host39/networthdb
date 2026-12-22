use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where the app on a device stands. Only the apps answer this, never the server.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    /// The address of the server, or `null` until the person connects to one.
    pub server: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConnectRequest {
    pub server: String,
}

/// Where the encryption of the account stands on this device.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum DeviceEncryptionState {
    Off,
    /// The account is encrypted, and this device does not have the key.
    Locked,
    /// The server says that encryption is off, but cannot prove it.
    Unproven,
    /// The records are on their way from the server.
    Loading,
    TurningOn,
    TurningOff,
    On,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum UnlockWayKind {
    /// The password of the sign-in.
    Password,
    Passphrase,
    RecoveryKey,
}

/// One way to unlock the account.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UnlockWay {
    pub id: String,
    pub kind: UnlockWayKind,
    pub label: String,
    /// The password of the sign-in changed since, so this way no longer works.
    pub is_stale: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeviceEncryption {
    pub state: DeviceEncryptionState,
    /// Another device does what `state` says. This one can take over.
    pub is_elsewhere: bool,
    /// Why the last sync did not work.
    pub problem: Option<String>,
    /// Changes that the server does not have yet.
    pub unsent: u64,
    /// The key stays in the secret store of the system. Without one the person unlocks the
    /// account at every start.
    pub is_remembered: bool,
    pub ways: Vec<UnlockWay>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ProgramAccess {
    Read,
    Write,
}

/// How a program on the same computer reaches the books of an encrypted account.
#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeviceProgram {
    pub access: ProgramAccess,
    pub url: String,
    pub token: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SetProgramRequest {
    pub access: ProgramAccess,
}

/// A new recovery key, which the person writes down before it is used.
#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RecoveryKeyResponse {
    pub recovery_key: String,
}

/// Turns encryption on, or replaces the key.
#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct NewKeyRequest {
    pub recovery_key: String,
    /// What the sign-in with the password gave the page, never the password itself.
    #[serde(default)]
    pub export_key: Option<String>,
    #[serde(default)]
    pub passphrase: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UnlockRequest {
    pub kind: UnlockWayKind,
    /// The passphrase, the recovery key, or what the sign-in with the password gave the page.
    pub secret: String,
}

macro_rules! redacted {
    ($($name:ident),*) => {
        $(impl std::fmt::Debug for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(concat!(stringify!($name), "([redacted])"))
            }
        })*
    };
}

redacted!(
    DeviceProgram,
    NewKeyRequest,
    RecoveryKeyResponse,
    UnlockRequest
);
