//! IMAP mailboxes, always over TLS and opened read-only.

mod bounded;

use std::io::ErrorKind;
use std::sync::Arc;
use std::time::Duration;

use async_imap::error::Error as ImapError;
use async_imap::{Client, Session};
use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use futures_util::TryStreamExt;
use jiff::ToSpan;
use networthdb_core::domains::mail::entities::ImapSettings;
use networthdb_core::domains::mail::matching::MailQuery;
use networthdb_core::ports::mail_reader::{Mailbox, Message};
use networthdb_core::{DomainError, DomainResult};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

use crate::imap::bounded::Bounded;
use crate::{MAX_MESSAGE_BYTES, message};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// For one command, which can bring a large mail.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);
const ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(1);
const HEADERS_AT_ONCE: usize = 50;
const MAX_HEADER_REPLY_BYTES: usize = 2 * 1024 * 1024;
const MESSAGE_REPLY_OVERHEAD: usize = 64 * 1024;
const LARGE_REPLY: &str = "The mail server sent more data than this job can read.";

type Connection = Session<Bounded<TlsStream<TcpStream>>>;

pub struct ImapServers {
    tls: TlsConnector,
}

pub struct ImapMailbox {
    server: Server,
    connection: Option<Connection>,
    /// The mails that match. The newest one is last.
    mails: Vec<Mail>,
}

struct Server {
    tls: TlsConnector,
    settings: ImapSettings,
    /// Changes when the server numbers its mails anew.
    numbering: Option<u32>,
}

#[derive(Debug)]
struct Mail {
    uid: u32,
    size: Option<u64>,
}

/// Why something with the server failed.
enum Failure {
    /// Another attempt can help.
    Connection,
    Refused(&'static str),
}

impl From<ImapError> for Failure {
    fn from(error: ImapError) -> Self {
        match error {
            ImapError::No(_) | ImapError::Bad(_) => {
                Self::Refused("The mail server refused a request.")
            }
            ImapError::Validate(_) => Self::Refused("The mail server cannot take these settings."),
            ImapError::Io(error) if error.kind() == ErrorKind::FileTooLarge => {
                Self::Refused(LARGE_REPLY)
            }
            _ => Self::Connection,
        }
    }
}

impl ImapServers {
    pub fn new(roots: RootCertStore) -> Self {
        let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("aws-lc-rs has the default versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self {
            tls: TlsConnector::from(Arc::new(config)),
        }
    }

    pub fn check(settings: &ImapSettings) -> DomainResult<()> {
        ServerName::try_from(settings.host.as_str())
            .map(|_| ())
            .map_err(|_| DomainError::validation("Host is invalid.").with_field("host"))
    }

    pub async fn search(
        &self,
        settings: &ImapSettings,
        query: &MailQuery,
    ) -> DomainResult<ImapMailbox> {
        let mut mailbox = ImapMailbox {
            server: Server {
                tls: self.tls.clone(),
                settings: settings.clone(),
                numbering: None,
            },
            connection: None,
            mails: Vec::new(),
        };
        let mut attempt = 1;
        loop {
            match mailbox.find(query).await {
                Ok(mails) => {
                    mailbox.mails = mails;
                    return Ok(mailbox);
                }
                Err(failure) => mailbox.recover(failure, &mut attempt).await?,
            }
        }
    }
}

impl ImapMailbox {
    async fn find(&mut self, query: &MailQuery) -> Result<Vec<Mail>, Failure> {
        find(self.open().await?, query).await
    }

    async fn fetch(&mut self, mail: &Mail) -> Result<Option<Vec<u8>>, Failure> {
        fetch(self.open().await?, mail).await
    }

    async fn open(&mut self) -> Result<&mut Connection, Failure> {
        match &mut self.connection {
            Some(connection) => Ok(connection),
            empty => Ok(empty.insert(self.server.connect().await?)),
        }
    }

    /// Prepares the next attempt, or fails when none is left.
    async fn recover(&mut self, failure: Failure, attempt: &mut u32) -> DomainResult<()> {
        self.connection = None;
        let message = match failure {
            Failure::Refused(message) => message,
            Failure::Connection if *attempt < ATTEMPTS => {
                sleep(RETRY_DELAY * *attempt).await;
                *attempt += 1;
                return Ok(());
            }
            // One answer for every reason, so that nobody can explore the network of this server
            // with it.
            Failure::Connection => "There is no secure connection to the mail server.",
        };
        Err(DomainError::business_rule(message, "MAIL_SERVER_FAILED"))
    }
}

#[async_trait]
impl Mailbox for ImapMailbox {
    fn len(&self) -> usize {
        self.mails.len()
    }

    async fn next(&mut self) -> DomainResult<Option<Message>> {
        let Some(mail) = self.mails.pop() else {
            return Ok(None);
        };
        if mail.size.is_some_and(|size| size > MAX_MESSAGE_BYTES) {
            return Ok(None);
        }
        let mut attempt = 1;
        let raw = loop {
            match self.fetch(&mail).await {
                Ok(raw) => break raw,
                Err(failure) => self.recover(failure, &mut attempt).await?,
            }
        };
        if self.mails.is_empty()
            && let Some(mut connection) = self.connection.take()
        {
            // The mails are here, so it does not matter how the goodbye goes.
            let _ = timeout(CONNECT_TIMEOUT, connection.logout()).await;
        }
        Ok(raw.and_then(|raw| message::parse(&raw)))
    }
}

impl Server {
    async fn connect(&mut self) -> Result<Connection, Failure> {
        let ImapSettings {
            host,
            port,
            username,
            password,
            folder,
        } = &self.settings;
        let name = ServerName::try_from(host.clone())
            .map_err(|_| Failure::Refused("The host of the mail server is invalid."))?;
        let stream = timeout(CONNECT_TIMEOUT, async {
            let stream = TcpStream::connect((host.as_str(), *port)).await?;
            self.tls.connect(name, stream).await
        });
        let stream = stream
            .await
            .map_err(|_| Failure::Connection)?
            .map_err(|_| Failure::Connection)?;
        let mut client = Client::new(Bounded::new(stream, MAX_HEADER_REPLY_BYTES));
        answered(async { Ok(client.read_response().await?) })
            .await?
            .ok_or(Failure::Connection)?;
        let login = async {
            client
                .login(username, password)
                .await
                .map_err(|error| error.0)
        };
        let mut connection = answered(login).await.map_err(|failure| match failure {
            Failure::Refused(_) => {
                Failure::Refused("The mail server refused the username or the password.")
            }
            Failure::Connection => Failure::Connection,
        })?;
        let mailbox = answered(connection.examine(encode_folder(folder)))
            .await
            .map_err(|failure| match failure {
                Failure::Refused(_) => Failure::Refused("The mail server has no such folder."),
                Failure::Connection => Failure::Connection,
            })?;
        if self.numbering.is_some() && self.numbering != mailbox.uid_validity {
            return Err(Failure::Refused(
                "The mailbox changed while it was read. Try again.",
            ));
        }
        self.numbering = mailbox.uid_validity;
        Ok(connection)
    }
}

async fn answered<T>(command: impl Future<Output = Result<T, ImapError>>) -> Result<T, Failure> {
    let answer = timeout(ANSWER_TIMEOUT, command).await;
    Ok(answer.map_err(|_| Failure::Connection)??)
}

/// The mails whose headers match, the newest last.
async fn find(connection: &mut Connection, query: &MailQuery) -> Result<Vec<Mail>, Failure> {
    connection.get_mut().limit(MAX_HEADER_REPLY_BYTES);
    let uids = answered(connection.uid_search(criteria(query))).await?;
    let mut uids: Vec<u32> = uids.into_iter().collect();
    uids.sort_unstable();
    let mut mails = Vec::new();
    for uids in uids.chunks(HEADERS_AT_ONCE) {
        let set: Vec<String> = uids.iter().map(u32::to_string).collect();
        let parts = "(UID RFC822.SIZE BODY.PEEK[HEADER])";
        connection.get_mut().limit(MAX_HEADER_REPLY_BYTES);
        let fetched = answered(async {
            let fetched = connection.uid_fetch(set.join(","), parts).await?;
            fetched.try_collect::<Vec<_>>().await
        });
        for fetch in fetched.await? {
            let Some((uid, headers)) = fetch.uid.zip(fetch.header()) else {
                continue;
            };
            let is_wanted = message::headers(headers)
                .is_some_and(|mail| query.accepts(&mail.subject, &mail.from, mail.received));
            if is_wanted {
                let size = fetch.size.map(u64::from);
                mails.push(Mail { uid, size });
            }
        }
        forget_news(connection);
    }
    mails.sort_unstable_by_key(|mail| mail.uid);
    Ok(mails)
}

/// `None` when the mail was deleted meanwhile.
async fn fetch(connection: &mut Connection, mail: &Mail) -> Result<Option<Vec<u8>>, Failure> {
    let uid = mail.uid;
    let limit = mail.size.unwrap_or(MAX_MESSAGE_BYTES) as usize + 1;
    connection.get_mut().limit(limit + MESSAGE_REPLY_OVERHEAD);
    let parts = format!("(UID BODY.PEEK[]<0.{limit}>)");
    let fetched = answered(async {
        let fetched = connection.uid_fetch(uid.to_string(), parts).await?;
        fetched.try_collect::<Vec<_>>().await
    });
    let fetched = fetched.await?;
    forget_news(connection);
    let mail = fetched.iter().find(|fetch| fetch.uid == Some(uid));
    let body = mail.and_then(|fetch| fetch.body());
    if body.is_some_and(|body| body.len() >= limit) {
        return Err(Failure::Refused(LARGE_REPLY));
    }
    Ok(body.map(<[u8]>::to_vec))
}

/// Servers also tell about other mails. The queue for that would fill up.
fn forget_news(connection: &mut Connection) {
    while connection.unsolicited_responses.try_recv().is_ok() {}
}

/// Narrows the search as far as every server understands it. The headers decide afterwards.
fn criteria(query: &MailQuery) -> String {
    let since = query.since.saturating_sub(1.day());
    let mut criteria = format!("SINCE {}", since.strftime("%-d-%b-%Y"));
    let subjects = query.rules.subjects.iter().map(|subject| subject.trim());
    let subjects: Vec<&str> = subjects.filter(|subject| !subject.is_empty()).collect();
    let is_plain = |subject: &&str| subject.chars().all(|c| c == ' ' || c.is_ascii_graphic());
    if subjects.iter().all(is_plain) {
        for (index, subject) in subjects.iter().enumerate() {
            let either = if index + 1 < subjects.len() {
                " OR"
            } else {
                ""
            };
            let subject = subject.replace('\\', "\\\\").replace('"', "\\\"");
            criteria.push_str(&format!("{either} SUBJECT \"{subject}\""));
        }
    }
    criteria
}

/// IMAP writes folder names in a UTF-7 of its own (RFC 3501, 5.1.3).
fn encode_folder(name: &str) -> String {
    let mut encoded = String::new();
    let mut wide: Vec<u8> = Vec::new();
    for character in name.chars().map(Some).chain([None]) {
        let plain = character.filter(|c| *c == ' ' || c.is_ascii_graphic());
        if plain.is_some() || character.is_none() {
            if !wide.is_empty() {
                let text = STANDARD_NO_PAD.encode(&wide).replace('/', ",");
                encoded.push_str(&format!("&{text}-"));
                wide.clear();
            }
        } else if let Some(character) = character {
            let units = character.encode_utf16(&mut [0; 2]).to_vec();
            wide.extend(units.into_iter().flat_map(u16::to_be_bytes));
        }
        match plain {
            Some('&') => encoded.push_str("&-"),
            Some(character) => encoded.push(character),
            None => {}
        }
    }
    encoded
}

#[cfg(test)]
mod tests;
