//! Reads mail to find statements: IMAP mailboxes over TLS, and Thunderbird profiles on this
//! machine. Nothing here changes, moves or marks a mail.

mod imap;
mod message;
mod thunderbird;

use std::path::PathBuf;

use async_trait::async_trait;
use networthdb_core::DomainResult;
use networthdb_core::domains::mail::entities::SourceSettings;
use networthdb_core::domains::mail::matching::MailQuery;
use networthdb_core::ports::mail_reader::{MailReader, Mailbox};
use tokio_rustls::rustls::RootCertStore;

use crate::imap::ImapServers;
use crate::thunderbird::Profiles;

/// Statement mails are small; a larger one is not worth holding in memory.
const MAX_MESSAGE_BYTES: u64 = 25 * 1024 * 1024;

pub struct MailSources {
    servers: ImapServers,
    profiles: Profiles,
}

impl MailSources {
    /// `profiles` is the folder with the Thunderbird profiles that people may read. Without it,
    /// there are none.
    pub fn new(profiles: Option<PathBuf>) -> Self {
        let roots = webpki_roots::TLS_SERVER_ROOTS.iter().cloned();
        Self {
            servers: ImapServers::new(RootCertStore::from_iter(roots)),
            profiles: Profiles::new(profiles),
        }
    }
}

#[async_trait]
impl MailReader for MailSources {
    async fn check(&self, settings: &SourceSettings) -> DomainResult<()> {
        match settings {
            SourceSettings::Imap(settings) => ImapServers::check(settings),
            SourceSettings::Thunderbird { profile } => self.profiles.check(profile).await,
        }
    }

    async fn search(
        &self,
        settings: &SourceSettings,
        query: &MailQuery,
    ) -> DomainResult<Box<dyn Mailbox>> {
        match settings {
            SourceSettings::Imap(settings) => {
                let mailbox = self.servers.search(settings, query).await?;
                Ok(Box::new(mailbox))
            }
            SourceSettings::Thunderbird { profile } => {
                let mailbox = self.profiles.search(profile, query).await?;
                Ok(Box::new(mailbox))
            }
        }
    }
}
