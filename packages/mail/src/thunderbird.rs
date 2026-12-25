//! Thunderbird profiles: each mail folder is one mbox file with an index (`.msf`) beside it.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use jiff::civil::Date;
use networthdb_core::domains::mail::matching::MailQuery;
use networthdb_core::ports::mail_reader::{Mailbox, Message};
use networthdb_core::{DomainError, DomainResult};

use crate::{MAX_MESSAGE_BYTES, message};

/// The folders of a profile that hold mail.
const ROOTS: [&str; 2] = ["ImapMail", "Mail/Local Folders"];
const MAX_HEADER_BYTES: usize = 256 * 1024;

pub struct Profiles(Option<PathBuf>);

/// Where a mail is on disk.
#[derive(Debug)]
struct Place {
    received: Option<Date>,
    file: PathBuf,
    start: u64,
    length: u64,
}

pub struct ProfileMailbox {
    /// The newest one last.
    places: Vec<Place>,
}

impl Profiles {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self(folder)
    }

    pub async fn check(&self, profile: &str) -> DomainResult<()> {
        self.open(profile).map(|_| ())
    }

    pub async fn search(&self, profile: &str, query: &MailQuery) -> DomainResult<ProfileMailbox> {
        let profile = self.open(profile)?;
        let query = query.clone();
        let places = blocking(move || {
            let mut places = Vec::new();
            for root in ROOTS {
                for file in mail_files(&profile.join(root))? {
                    scan(&file, &query, &mut places)?;
                }
            }
            places.sort_by_key(|place| place.received);
            Ok(places)
        });
        Ok(ProfileMailbox {
            places: places.await?,
        })
    }

    /// The folder of a profile, which has to lie directly in the shared one.
    fn open(&self, profile: &str) -> DomainResult<PathBuf> {
        let Some(folder) = &self.0 else {
            let message = "Thunderbird profiles are not set up on this server.";
            return Err(DomainError::validation(message).with_field("kind"));
        };
        let missing = || {
            DomainError::validation("There is no such Thunderbird profile.").with_field("profile")
        };
        let mut parts = Path::new(profile).components();
        let (Some(Component::Normal(name)), None) = (parts.next(), parts.next()) else {
            return Err(missing());
        };
        let path = folder.join(name);
        let is_folder = fs::symlink_metadata(&path).is_ok_and(|entry| entry.is_dir());
        if is_folder { Ok(path) } else { Err(missing()) }
    }
}

#[async_trait]
impl Mailbox for ProfileMailbox {
    fn len(&self) -> usize {
        self.places.len()
    }

    async fn next(&mut self) -> DomainResult<Option<Message>> {
        let Some(place) = self.places.pop() else {
            return Ok(None);
        };
        if place.length > MAX_MESSAGE_BYTES {
            return Ok(None);
        }
        blocking(move || {
            let mut file = File::open(&place.file)?;
            file.seek(SeekFrom::Start(place.start))?;
            let mut raw = Vec::new();
            file.take(place.length).read_to_end(&mut raw)?;
            Ok(message::parse(&raw))
        })
        .await
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> DomainResult<T> {
    let result = tokio::task::spawn_blocking(work).await;
    result
        .unwrap_or_else(|error| Err(io::Error::other(error)))
        .map_err(|error| DomainError::internal("mail.thunderbird.read.failed", error))
}

/// The files with mail in a folder and those below. Links are left out, so nothing outside the
/// profile is read.
fn mail_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                let mut index = path.clone().into_os_string();
                index.push(".msf");
                if Path::new(&index).is_file() {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Adds the mails of a file whose headers match.
fn scan(path: &Path, query: &MailQuery, places: &mut Vec<Place>) -> io::Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut line = Vec::new();
    let mut headers = Vec::new();
    let mut is_header = false;
    let mut current: Option<Place> = None;
    let mut position = 0;
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line)? as u64;
        let is_start = line.starts_with(b"From ");
        if length == 0 || is_start {
            if let Some(mut place) = current.take() {
                place.length = position - place.start;
                places.push(place);
            }
            if length == 0 {
                return Ok(());
            }
            headers.clear();
            is_header = true;
        } else if is_header {
            let is_blank = line.iter().all(u8::is_ascii_whitespace);
            headers.extend_from_slice(&line);
            if is_blank || headers.len() > MAX_HEADER_BYTES {
                is_header = false;
                let start = position + length - headers.len() as u64;
                current = message::headers(&headers)
                    .filter(|mail| query.accepts(&mail.subject, &mail.from, mail.received))
                    .map(|mail| Place {
                        received: mail.received,
                        file: path.to_owned(),
                        start,
                        length: 0,
                    });
            }
        }
        position += length;
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use networthdb_core::domains::accounts::entities::MailRules;
    use tempfile::TempDir;

    use super::*;
    use crate::message::tests::mail;

    fn profiles() -> TempDir {
        let shared = tempfile::tempdir().expect("a folder");
        let inbox = shared.path().join("home/ImapMail/mail.example");
        fs::create_dir_all(inbox.join("INBOX.sbd")).expect("folders");
        let write = |name: &str, content: &str| {
            fs::write(inbox.join(name), content).expect("written");
        };
        let statement = |day: &str| {
            let mail = mail("Card Statement", day, "Your card");
            format!("From - Tue Jul 02 10:00:00 2024\r\nX-Mozilla-Status: 0001\r\n{mail}\r\n")
        };
        let offer = format!("From - x\r\n{}\r\n", mail("Offers", "3 Jul 2024", ""));
        let old = statement("2 Jul 2022");
        write("INBOX", &[statement("2 Jul 2024"), offer, old].concat());
        write("INBOX.msf", "");
        write("INBOX.sbd/Bank", &statement("6 Aug 2024"));
        write("INBOX.sbd/Bank.msf", "");
        write("no-index", &statement("4 Sep 2024"));
        shared
    }

    fn query() -> MailQuery {
        MailQuery {
            rules: MailRules {
                subjects: vec!["card statement".to_owned()],
                from_addresses: vec!["bank.example".to_owned()],
                ..MailRules::default()
            },
            since: date(2024, 1, 1),
            until: None,
        }
    }

    #[tokio::test]
    async fn finds_the_newest_mails_first() {
        let shared = profiles();
        let profiles = Profiles::new(Some(shared.path().to_owned()));
        let mut mailbox = profiles.search("home", &query()).await.expect("read");
        assert_eq!(mailbox.len(), 2);
        for day in [date(2024, 8, 6), date(2024, 7, 2)] {
            let message = mailbox.next().await.expect("read").expect("a mail");
            assert_eq!(message.sent, Some(day));
            assert_eq!(message.files.len(), 1);
            assert!(message.body.contains("Your card"));
        }
    }

    #[tokio::test]
    async fn stays_in_the_shared_folder() {
        let shared = profiles();
        fs::create_dir(shared.path().join("profiles")).expect("a folder");
        let profiles = Profiles::new(Some(shared.path().join("profiles")));
        for name in ["..", "../home", "/etc", ".", "", "none"] {
            assert!(profiles.check(name).await.is_err(), "{name}");
        }
        assert!(Profiles::new(None).check("home").await.is_err());
        #[cfg(unix)]
        {
            let link = shared.path().join("profiles/link");
            std::os::unix::fs::symlink(shared.path().join("home"), link).expect("a link");
            assert!(profiles.check("link").await.is_err());
        }
    }
}
