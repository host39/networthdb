use std::fmt;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Where the mail is. The API never returns a password.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MailSourceSettings {
    /// A mailbox on a server, reached over TLS.
    Imap {
        host: String,
        port: u16,
        username: String,
        folder: String,
    },
    /// A Thunderbird profile in the folder that the operator shares with the server.
    Thunderbird { profile: String },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MailSource {
    pub id: Uuid,
    pub label: String,
    pub settings: MailSourceSettings,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MailSourceInput {
    Imap {
        host: String,
        /// 993 when it is missing.
        port: Option<u16>,
        username: String,
        /// Leave it out to keep the one of the source. Another server or user name needs it again.
        password: Option<String>,
        /// `INBOX` when it is missing.
        folder: Option<String>,
    },
    Thunderbird {
        profile: String,
    },
}

/// Creates a source or replaces its settings.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct SaveMailSourceRequest {
    pub label: String,
    pub settings: MailSourceInput,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// How far a job is and what it found.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// Mails to read, in the sources reached so far.
    pub found: u64,
    pub read: u64,
    /// Mails that match the rules of the account.
    pub matched: u64,
    /// New statement files.
    pub stored: u64,
    /// Statement files that were there already.
    pub known: u64,
    /// Files that are no statement of this account.
    pub other: u64,
    /// Mails that could not be read. The next job tries them again.
    pub skipped: u64,
    /// What needs a look, such as a file that no password opens.
    pub warnings: Vec<String>,
    #[serde(default)]
    pub pending: u64,
}

/// Fetches the statements of an account from every mail source.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SyncJob {
    pub id: Uuid,
    pub account_id: Uuid,
    pub status: JobStatus,
    pub report: SyncReport,
    /// Why it failed.
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

impl fmt::Debug for MailSourceInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("MailSourceInput([redacted])")
    }
}
