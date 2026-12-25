use std::sync::Mutex;

use jiff::civil::date;
use networthdb_core::domains::accounts::entities::MailRules;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;

use super::*;
use crate::message::tests::mail;

/// A mail server with one account. It hangs up once in the middle of a mail.
struct FakeServer {
    servers: ImapServers,
    settings: ImapSettings,
    commands: Arc<Mutex<Vec<String>>>,
}

fn mails() -> Vec<(u32, String)> {
    vec![
        (3, mail("Card Statement", "4 Jun 2024", "June")),
        (7, mail("Card Statement Offers", "4 Jan 2020", "Old")),
        (12, mail("Your card statement", "3 Jul 2024", "July")),
        (15, mail("Lunch", "3 Jul 2024", "")),
    ]
}

fn answer(tag: &str, command: &str, reported_size: Option<usize>) -> String {
    let mut answer = String::new();
    let fetch = command.strip_prefix("UID FETCH ");
    let result = if command.starts_with("LOGIN") {
        match command {
            r#"LOGIN "someone" "se\"cret""# => "OK done",
            _ => "NO [AUTHENTICATIONFAILED] Invalid credentials",
        }
    } else if command.starts_with("EXAMINE") {
        answer.push_str("* 4 EXISTS\r\n* OK [UIDVALIDITY 9] valid\r\n");
        match command {
            r#"EXAMINE "INBOX""# => "OK [READ-ONLY] done",
            _ => "NO no such mailbox",
        }
    } else if command.starts_with("UID SEARCH") {
        answer.push_str("* SEARCH 12 3 15 7\r\n");
        "OK done"
    } else if let Some((uids, parts)) = fetch.and_then(|fetch| fetch.split_once(' ')) {
        for (index, (uid, raw)) in mails().iter().enumerate() {
            if !uids.split(',').any(|wanted| wanted == uid.to_string()) {
                continue;
            }
            let headers = raw.split_inclusive("\r\n\r\n").next().unwrap_or_default();
            let (part, text) = if parts.contains("HEADER") {
                ("BODY[HEADER]", headers)
            } else if let Some((_, limit)) = parts.split_once("<0.") {
                let limit: usize = limit.trim_end_matches(">)").parse().expect("byte count");
                (
                    "BODY[]<0>",
                    &raw[..raw.floor_char_boundary(limit.min(raw.len()))],
                )
            } else {
                ("BODY[]", raw.as_str())
            };
            let (sequence, size, length) =
                (index + 1, reported_size.unwrap_or(raw.len()), text.len());
            answer.push_str(&format!(
                "* {sequence} FETCH (UID {uid} RFC822.SIZE {size} {part} {{{length}}}\r\n{text})\r\n"
            ));
        }
        "OK done"
    } else if command == "LOGOUT" {
        "OK bye"
    } else {
        "BAD unknown command"
    };
    format!("{answer}{tag} {result}\r\n")
}

async fn serve(folder: &str, password: &str) -> FakeServer {
    serve_with_size(folder, password, None).await
}

async fn serve_with_size(folder: &str, password: &str, reported_size: Option<usize>) -> FakeServer {
    let key = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).expect("a key");
    let certificate = key.cert.der().clone();
    let private = PrivatePkcs8KeyDer::from(key.signing_key.serialize_der());
    let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate.clone()], private.into())
        .expect("a certificate");
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let commands = Arc::new(Mutex::new(Vec::new()));
    let log = commands.clone();
    tokio::spawn(async move {
        let mut hangs_up = true;
        while let Ok((stream, _)) = listener.accept().await {
            let Ok(stream) = acceptor.accept(stream).await else {
                continue;
            };
            let mut stream = BufReader::new(stream);
            stream.write_all(b"* OK ready\r\n").await.expect("sent");
            loop {
                let mut line = String::new();
                if !matches!(stream.read_line(&mut line).await, Ok(1..)) {
                    break;
                }
                let (tag, command) = line.trim_end().split_once(' ').expect("a command");
                log.lock().expect("a log").push(command.to_owned());
                let answer = answer(tag, command, reported_size);
                let is_cut = hangs_up && command.contains("BODY.PEEK[]");
                let length = if is_cut {
                    answer.len() / 2
                } else {
                    answer.len()
                };
                let sent = stream.write_all(&answer.as_bytes()[..length]).await;
                if sent.is_err() || stream.flush().await.is_err() || is_cut {
                    hangs_up &= !is_cut;
                    break;
                }
            }
        }
    });
    let mut roots = RootCertStore::empty();
    roots.add(certificate).expect("a root");
    FakeServer {
        servers: ImapServers::new(roots),
        settings: ImapSettings {
            host: "localhost".to_owned(),
            port,
            username: "someone".to_owned(),
            password: password.to_owned(),
            folder: folder.to_owned(),
        },
        commands,
    }
}

#[tokio::test]
async fn refuses_a_body_that_exceeds_the_listed_message_size() {
    let server = serve_with_size("INBOX", "se\"cret", Some(32)).await;
    let mut mailbox = server
        .servers
        .search(&server.settings, &query(&["card statement"]))
        .await
        .expect("mail listed");
    match mailbox.next().await {
        Err(error) => assert_eq!(error.public_message(), LARGE_REPLY),
        Ok(_) => panic!("message must be refused"),
    }
}

fn query(subjects: &[&str]) -> MailQuery {
    MailQuery {
        rules: MailRules {
            subjects: subjects
                .iter()
                .map(|subject| (*subject).to_owned())
                .collect(),
            from_addresses: vec!["bank.example".to_owned()],
            ..MailRules::default()
        },
        since: date(2024, 1, 1),
        until: None,
    }
}

#[tokio::test]
async fn reads_the_matching_mails_and_survives_a_lost_connection() {
    let server = serve("INBOX", "se\"cret").await;
    let query = query(&["card statement"]);
    let mailbox = server.servers.search(&server.settings, &query).await;
    let mut mailbox = mailbox.expect("found");
    assert_eq!(mailbox.len(), 2);
    for day in [date(2024, 7, 3), date(2024, 6, 4)] {
        let message = mailbox.next().await.expect("read").expect("a mail");
        assert_eq!(message.sent, Some(day));
        assert_eq!(message.files.len(), 1);
    }
    assert!(mailbox.is_empty());

    let commands = server.commands.lock().expect("a log");
    let count = |start: &str| {
        let commands = commands.iter();
        commands
            .filter(|command| command.starts_with(start))
            .count()
    };
    assert_eq!(count("LOGIN"), 2);
    assert_eq!(count("LOGOUT"), 1);
    // Nothing that changes a mailbox, such as SELECT or FETCH BODY[], which marks a mail as read.
    let harmless = ["LOGIN", "EXAMINE", "UID SEARCH", "UID FETCH", "LOGOUT"];
    assert_eq!(harmless.map(count).iter().sum::<usize>(), commands.len());
    assert!(commands.iter().all(|command| !command.contains(" BODY[")));
}

#[tokio::test]
async fn says_what_is_wrong() {
    for (folder, password, message) in [
        (
            "INBOX",
            "wrong",
            "The mail server refused the username or the password.",
        ),
        ("None", "se\"cret", "The mail server has no such folder."),
    ] {
        let server = serve(folder, password).await;
        let found = server
            .servers
            .search(&server.settings, &query(&["card"]))
            .await;
        let error = found.err().expect("refused");
        assert_eq!(error.to_string(), message);
        assert_eq!(error.code(), "MAIL_SERVER_FAILED");
    }
}

#[tokio::test]
async fn trusts_known_certificates_only() {
    let server = serve("INBOX", "se\"cret").await;
    let strangers = ImapServers::new(RootCertStore::empty());
    let found = strangers.search(&server.settings, &query(&["card"])).await;
    assert_eq!(
        found.err().expect("refused").to_string(),
        "There is no secure connection to the mail server."
    );
    assert!(server.commands.lock().expect("a log").is_empty());
}

#[test]
fn narrows_the_search() {
    let since = "SINCE 31-Dec-2023";
    assert_eq!(
        criteria(&query(&["One \"a\"", " ", "Two", "Three"])),
        format!(r#"{since} OR SUBJECT "One \"a\"" OR SUBJECT "Two" SUBJECT "Three""#)
    );
    // Not every server takes other characters, and a line break would start a new command.
    assert_eq!(criteria(&query(&["One", "Z\u{fc}rich"])), since);
    assert_eq!(criteria(&query(&["One\r\nA1 LOGOUT"])), since);
}

#[test]
fn encodes_folder_names() {
    assert_eq!(encode_folder("Bank & Co/2024"), "Bank &- Co/2024");
    assert_eq!(
        encode_folder("~peter/mail/台北/日本語"),
        "~peter/mail/&U,BTFw-/&ZeVnLIqe-"
    );
}
