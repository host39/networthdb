use std::fmt;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::text;
use crate::shared::types::UserId;

const MAX_NAME: usize = 200;
const MAX_PASSWORD: usize = 1000;
const MAX_WARNINGS: usize = 100;
/// A job that was cut off this often has probably brought the server down itself.
const MAX_ATTEMPTS: u32 = 3;

/// A mailbox on an IMAP server, reached over TLS.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct ImapSettings {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub folder: String,
}

/// Sealed at rest as one value. `Debug` hides it.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceSettings {
    Imap(ImapSettings),
    /// A profile in the folder that the operator shares with the server.
    Thunderbird {
        profile: String,
    },
}

impl fmt::Debug for SourceSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SourceSettings([redacted])")
    }
}

/// Where the owner's mail is.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSource {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub label: String,
    pub settings: SourceSettings,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What the owner enters for a source.
#[derive(Clone, Debug)]
pub struct SourceDraft {
    pub label: String,
    pub settings: SettingsDraft,
}

#[derive(Clone)]
pub enum SettingsDraft {
    Imap {
        host: String,
        port: u16,
        username: String,
        /// `None` keeps the one of the source.
        password: Option<String>,
        folder: String,
    },
    Thunderbird {
        profile: String,
    },
}

impl fmt::Debug for SettingsDraft {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SettingsDraft([redacted])")
    }
}

impl MailSource {
    pub fn new(user_id: UserId, draft: SourceDraft, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            label: label(&draft)?,
            settings: draft.settings.checked(None)?,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn updated(&self, draft: SourceDraft, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            label: label(&draft)?,
            settings: draft.settings.checked(Some(&self.settings))?,
            updated_at: now,
            ..self.clone()
        })
    }
}

fn label(draft: &SourceDraft) -> DomainResult<String> {
    text::required(&draft.label, "label", MAX_NAME, "Label is invalid.")
}

impl SettingsDraft {
    fn checked(self, current: Option<&SourceSettings>) -> DomainResult<SourceSettings> {
        match self {
            Self::Thunderbird { profile } => Ok(SourceSettings::Thunderbird {
                profile: text::required(&profile, "profile", MAX_NAME, "Profile is invalid.")?,
            }),
            Self::Imap {
                host,
                port,
                username,
                password,
                folder,
            } => {
                let host = text::required(&host, "host", MAX_NAME, "Host is invalid.")?;
                let username =
                    text::required(&username, "username", MAX_NAME, "Username is invalid.")?;
                if port == 0 {
                    return Err(DomainError::validation("Port is invalid.").with_field("port"));
                }
                let password = match (password, current) {
                    (Some(password), _) => password,
                    // Otherwise a stolen session could send the password to a server of its own.
                    (None, Some(SourceSettings::Imap(old)))
                        if (&old.host, old.port, &old.username) == (&host, port, &username) =>
                    {
                        old.password.clone()
                    }
                    (None, _) => String::new(),
                };
                let is_password = !password.is_empty()
                    && password.len() <= MAX_PASSWORD
                    && !password.chars().any(char::is_control);
                if !is_password {
                    let message = "Enter the password of this mailbox.";
                    return Err(DomainError::validation(message).with_field("password"));
                }
                Ok(SourceSettings::Imap(ImapSettings {
                    host,
                    port,
                    username,
                    password,
                    folder: text::optional(
                        Some(&folder),
                        "folder",
                        MAX_NAME,
                        "Folder is invalid.",
                    )?
                    .unwrap_or_else(|| "INBOX".to_owned()),
                }))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl JobStatus {
    const ALL: [Self; 5] = [
        Self::Queued,
        Self::Running,
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

impl std::str::FromStr for JobStatus {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
            .ok_or_else(|| value.to_owned())
    }
}

/// How far a job is and what it found.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SyncReport {
    /// Mails that the search returned, in the sources read so far.
    pub found: u64,
    pub read: u64,
    /// Mails that match the rules of the account.
    pub matched: u64,
    /// Statement files that are new.
    pub stored: u64,
    #[serde(default)]
    pub pending: u64,
    /// Statement files that were there already.
    pub known: u64,
    /// Files that are no statement of this account.
    pub other: u64,
    /// Mails that could not be fetched or read.
    pub skipped: u64,
    /// What the owner has to look at, such as a file that no password opens.
    pub warnings: Vec<String>,
}

impl SyncReport {
    pub fn warn(&mut self, warning: String) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(warning);
        }
    }
}

/// Fetches the statements of one account from every source of its owner.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncJob {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub account_id: Uuid,
    pub status: JobStatus,
    pub report: SyncReport,
    /// Why it failed.
    pub error: Option<String>,
    /// How often it was started. More than once means that the server stopped meanwhile.
    pub attempts: u32,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

impl SyncJob {
    pub fn new(user_id: UserId, account_id: Uuid, now: Timestamp) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            account_id,
            status: JobStatus::Queued,
            report: SyncReport::default(),
            error: None,
            attempts: 0,
            created_at: now,
            finished_at: None,
        }
    }

    pub fn is_worn_out(&self) -> bool {
        self.attempts > MAX_ATTEMPTS
    }

    pub fn finish(&mut self, error: Option<String>, now: Timestamp) {
        self.status = match error {
            Some(_) => JobStatus::Failed,
            None => JobStatus::Completed,
        };
        self.error = error;
        self.finished_at = Some(now);
    }

    pub fn is_running() -> DomainError {
        DomainError::business_rule("This account is already being synced.", "SYNC_ACTIVE")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(host: &str, password: Option<&str>) -> SourceDraft {
        SourceDraft {
            label: "Mail".to_owned(),
            settings: SettingsDraft::Imap {
                host: host.to_owned(),
                port: 993,
                username: "someone".to_owned(),
                password: password.map(str::to_owned),
                folder: " ".to_owned(),
            },
        }
    }

    #[test]
    fn a_password_stays_with_its_server() {
        let user = UserId::new(Uuid::now_v7());
        let now = Timestamp::UNIX_EPOCH;
        assert!(MailSource::new(user, draft("one.example", None), now).is_err());
        let source =
            MailSource::new(user, draft("one.example", Some("secret")), now).expect("valid");
        assert!(!format!("{source:?}").contains("secret"));
        let same = source.updated(draft("one.example", None), now);
        assert_eq!(same.expect("valid").settings, source.settings);
        let moved = source.updated(draft("two.example", None), now);
        let error = moved.expect_err("asks for the password");
        assert_eq!(error.to_string(), "Enter the password of this mailbox.");
        assert!(
            source
                .updated(draft("two.example", Some("new\r\n")), now)
                .is_err()
        );
    }
}
