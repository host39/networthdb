use async_trait::async_trait;
use jiff::civil::Date;

use crate::domains::mail::entities::SourceSettings;
use crate::domains::mail::matching::MailQuery;
use crate::ports::statement_reader::NamedFile;
use crate::shared::errors::DomainResult;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub subject: String,
    /// The address alone.
    pub from: String,
    pub sent: Option<Date>,
    /// When it was sent, or sent again.
    pub received: Option<Date>,
    /// Its text and the names of its attachments.
    pub body: String,
    /// The attachments that can be statements, with the extension of what they are.
    pub files: Vec<NamedFile>,
}

/// The mails of a source that may match a query, the newest first.
#[async_trait]
pub trait Mailbox: Send {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `None` stands for a mail that could not be fetched or read.
    async fn next(&mut self) -> DomainResult<Option<Message>>;
}

/// Reads mail without changing it.
#[async_trait]
pub trait MailReader: Send + Sync {
    /// Fails when this server cannot use such a source.
    async fn check(&self, settings: &SourceSettings) -> DomainResult<()>;

    async fn search(
        &self,
        settings: &SourceSettings,
        query: &MailQuery,
    ) -> DomainResult<Box<dyn Mailbox>>;
}
