use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ExportBackupRequest {
    /// At least 12 characters. The server does not keep it, and nobody can open the backup
    /// without it.
    pub password: String,
}

/// How much a restore brought back.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RestoredBackup {
    pub accounts: u64,
    pub transactions: u64,
    pub statements: u64,
    /// The files of the statements.
    pub files: u64,
}

impl fmt::Debug for ExportBackupRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ExportBackupRequest([redacted])")
    }
}
