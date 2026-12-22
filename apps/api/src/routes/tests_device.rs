//! Encrypted accounts between the apps (`packages/device`) and the server on Postgres.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use networthdb_device::{Device, MemoryStore, Options, SecretStore};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::helpers::testing::{Client, Server};
use crate::routes::tests::{Assistant, Owner, count, id};

const PDF: &[u8] =
    include_bytes!("../../../../packages/statements/tests/fixtures/files/onecard.pdf");

/// The path and the body.
type Sent = (String, Vec<u8>);

/// The way to the server, which can break.
#[derive(Clone, Default)]
struct Line {
    /// The requests until it breaks, or 0.
    left: Arc<AtomicUsize>,
    /// Whether the last request still reaches the server, and only its answer gets lost.
    loses_answer: Arc<AtomicBool>,
    is_broken: Arc<AtomicBool>,
    /// What went through it.
    sent: Arc<Mutex<Vec<Sent>>>,
}

impl Line {
    async fn connect(&self, app: Router) -> String {
        let line = self.clone();
        let app = app.layer(from_fn(move |request, next| {
            line.clone().pass(request, next)
        }));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = listener.local_addr().expect("the address");
        tokio::spawn(async move { axum::serve(listener, app).await });
        format!("http://{address}")
    }

    async fn pass(self, request: Request, next: Next) -> Response {
        let broken = || StatusCode::BAD_GATEWAY.into_response();
        if self.is_broken.load(Ordering::SeqCst) {
            return broken();
        }
        let left = self.left.load(Ordering::SeqCst);
        if left > 0 {
            self.left.store(left - 1, Ordering::SeqCst);
        }
        if left == 1 {
            self.is_broken.store(true, Ordering::SeqCst);
            if !self.loses_answer.load(Ordering::SeqCst) {
                return broken();
            }
        }
        let (parts, body) = request.into_parts();
        let body = body.collect().await.expect("the body").to_bytes();
        let path = parts.uri.path().to_owned();
        let sent = (path, body.to_vec());
        self.sent.lock().expect("the lock").push(sent);
        let response = next.run(Request::from_parts(parts, body.into())).await;
        if left == 1 { broken() } else { response }
    }

    fn break_after(&self, requests: usize, loses_answer: bool) {
        self.loses_answer.store(loses_answer, Ordering::SeqCst);
        self.left.store(requests, Ordering::SeqCst);
    }

    fn repair(&self) {
        self.left.store(0, Ordering::SeqCst);
        self.is_broken.store(false, Ordering::SeqCst);
    }
}

/// An installed app.
struct App {
    folder: TempDir,
    secrets: Arc<MemoryStore>,
    line: Line,
    url: String,
    /// The person at the app's window.
    client: Client,
}

impl App {
    async fn install(server: &Server, person: &Client) -> Self {
        let line = Line::default();
        let url = line.connect(server.app.clone()).await;
        let folder = TempDir::new().expect("a folder");
        let secrets = Arc::new(MemoryStore::default());
        let client = person.at(Router::new());
        let mut app = Self {
            folder,
            secrets,
            line,
            url,
            client,
        };
        app.restart().await;
        let server = json!({ "server": app.url });
        app.client.json("PUT", "/device", server).await.ok();
        app
    }

    async fn stop(&mut self) {
        self.client = self.client.at(Router::new());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    async fn restart(&mut self) {
        self.stop().await;
        let secrets: Arc<dyn SecretStore> = self.secrets.clone();
        let device = Device::open(Options {
            folder: self.folder.path().to_owned(),
            name: "NetworthDB for Tests",
            secrets,
            mail_folder: None,
        });
        let device = Arc::new(device.expect("the app opens"));
        let window = move |request: Request| {
            let device = Arc::clone(&device);
            async move {
                let (parts, body) = request.into_parts();
                let body = body.collect().await.expect("the body").to_bytes();
                device.handle(Request::from_parts(parts, body)).await
            }
        };
        self.client = self.client.at(Router::new().fallback(window));
    }

    async fn status(&self) -> Value {
        self.client.get("/device/encryption").await.ok()
    }

    /// Waits for a state in which nothing is left to send.
    async fn reaches(&self, state: &str) {
        let mut status = Value::Null;
        for _ in 0..500 {
            let response = self.client.get("/device/encryption").await;
            status = response.body;
            let status = status.get("data").unwrap_or(&status);
            if status["state"] == state && status["unsent"] == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("not {state}: {status}");
    }

    async fn recovery_key(&self) -> String {
        let made = self
            .client
            .post("/device/encryption/recovery-key", json!({}))
            .await
            .ok();
        made["recoveryKey"].as_str().expect("a key").to_owned()
    }

    async fn turn_on(&self) -> String {
        let key = self.recovery_key().await;
        let body = json!({ "recoveryKey": key, "passphrase": "correct horse battery" });
        self.client.post("/device/encryption", body).await.ok();
        key
    }

    async fn unlock(&self, kind: &str, secret: &str) -> (StatusCode, Value) {
        let body = json!({ "kind": kind, "secret": secret });
        let response = self.client.post("/device/encryption/unlock", body).await;
        (response.status, response.body)
    }
}

/// An owner with a record of every kind but mail, and what the API says about all of them.
async fn rich_owner(server: &Server) -> (Owner, Vec<Value>) {
    let owner = Owner::new(server, "owner").await;
    let food = owner.category("Eating", None).await;
    let tag = json!({ "name": "holiday" });
    let tag = id(&owner.client.post("/api/v1/tags", tag).await.ok());
    let mut payment = owner.payment("2024-06-01", 500, &owner.expense);
    payment["categoryId"] = json!(food);
    payment["tagIds"] = json!([tag]);
    owner.add(payment).await;
    let group = json!({ "title": "All" });
    let group = owner.client.post("/api/v1/rule-groups", group).await.ok();
    let rule = json!({
        "groupId": group["id"],
        "title": "Food",
        "when": { "op": "and", "items": [{ "type": "description_contains", "value": "PAY" }] },
        "actions": [{ "type": "set_category", "categoryId": food }],
    });
    owner.client.post("/api/v1/rules", rule).await.ok();
    let source = json!({ "label": "Mail", "settings": {
        "kind": "imap", "host": "mail.example.com", "port": 993,
        "username": "me", "password": "mail password", "folder": "INBOX" } });
    owner.client.post("/api/v1/sources", source).await.ok();
    let card = owner.card("example").await;
    owner.upload_to(&card, "a.pdf", "", PDF).await;
    let everything = owner.everything().await;
    (owner, everything)
}

fn at_app(owner: &Owner, app: &App) -> Owner {
    let mut owner = owner.clone();
    owner.client = app.client.clone();
    owner
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn two_devices_share_an_encrypted_account() {
    let server = Server::start().await;
    let (owner, before) = rich_owner(&server).await;
    let first = App::install(&server, &owner.client).await;
    assert_eq!(first.status().await["state"], "off");
    assert_eq!(at_app(&owner, &first).everything().await, before);
    let key = first.turn_on().await;
    first.reaches("on").await;
    for table in ["accounts", "transactions", "mail_sources", "statements"] {
        assert_eq!(count(&server, table).await, 0, "{table}");
    }
    assert_eq!(at_app(&owner, &first).everything().await, before);

    // The other device is locked: it shows nothing and sends nothing.
    let second = App::install(&server, &owner.client).await;
    assert_eq!(second.status().await["state"], "locked");
    second.line.sent.lock().expect("the lock").clear();
    let refused = second.client.get("/api/v1/accounts").await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "ENCRYPTION_REQUIRED");
    let tag = json!({ "name": "a secret" });
    let refused = second.client.post("/api/v1/tags", tag.clone()).await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "ENCRYPTION_REQUIRED");
    assert!(second.line.sent.lock().expect("the lock").is_empty());
    let (status, _) = second.unlock("passphrase", "wrong horse battery").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = second.unlock("recovery_key", &key).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    second.reaches("on").await;
    let there = at_app(&owner, &second);
    assert_eq!(there.everything().await, before);

    // The file comes from the server when somebody opens it.
    let accounts = second.client.get("/api/v1/accounts").await.ok();
    let accounts = accounts["items"].as_array().expect("items").iter();
    let mut card = accounts.filter(|account| account["accountType"] == "credit_card");
    let card = id(card.next_back().expect("the card"));
    let statements = format!("/api/v1/accounts/{card}/statements");
    let overview = second.client.get(&statements).await.ok();
    let file = format!("{statements}/{}/files/pdf", id(&overview["statements"][0]));
    assert_eq!(second.client.get(&file).await.bytes, PDF);

    // A change reaches the server sealed, and then the first device.
    second.client.post("/api/v1/tags", tag).await.ok();
    second.reaches("on").await;
    let sent = second.line.sent.lock().expect("the lock").clone();
    let has =
        |body: &[u8], text: &str| body.windows(text.len()).any(|part| part == text.as_bytes());
    assert!(!sent.is_empty() && !sent.iter().any(|(_, body)| has(body, "secret")));
    let mut first = first;
    first.restart().await;
    first.reaches("on").await;
    wait_for(&first, &second, &owner).await;

    // Another key: the first device goes on, the second one asks for the new key.
    let key = first.recovery_key().await;
    let body = json!({ "recoveryKey": key });
    let replaced = first.client.json("PUT", "/device/encryption/key", body);
    replaced.await.ok();
    first.reaches("on").await;
    let old =
        "SELECT count(*) FROM sealed_records WHERE kid <> (SELECT max(kid) FROM sealed_files)";
    let old: i64 = sqlx::query_scalar(old)
        .fetch_one(&server.database.pool)
        .await
        .expect("count");
    assert_eq!(old, 0);
    let mut second = second;
    second.restart().await;
    assert_eq!(second.status().await["state"], "locked");
    second.unlock("recovery_key", &key).await;
    second.reaches("on").await;
    wait_for(&first, &second, &owner).await;
    assert_eq!(second.client.get(&file).await.bytes, PDF);

    // Without the server, the device still has everything.
    let everything = at_app(&owner, &second).everything().await;
    let person = second.client.get("/api/auth/me").await.ok();
    second.line.is_broken.store(true, Ordering::SeqCst);
    second.restart().await;
    assert_eq!(second.client.get("/api/auth/me").await.ok(), person);
    assert_eq!(at_app(&owner, &second).everything().await, everything);
    second.line.repair();

    // Signing out leaves nothing on the device.
    second.client.post("/api/auth/logout", json!({})).await;
    let left = std::fs::read_dir(second.folder.path().join("accounts")).expect("the folder");
    let left = left.map(|file| file.expect("a file").file_name());
    assert!(
        !left
            .into_iter()
            .any(|name| name.to_string_lossy().contains(".db"))
    );
    server.database.drop().await;
}

/// A program on the same computer reads the books with the token of the app, and nothing else.
#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn programs_read_an_encrypted_account_on_the_computer() {
    let server = Server::start().await;
    let (owner, _) = rich_owner(&server).await;
    let mut app = App::install(&server, &owner.client).await;
    let program = "/device/encryption/program";
    let refused = app.client.get(program).await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "ENCRYPTION_LOCKED");
    app.turn_on().await;
    app.reaches("on").await;
    assert_eq!(app.client.get(program).await.ok(), Value::Null);
    let read = json!({ "access": "read" });
    app.client.json("PUT", program, read).await.ok();
    app.restart().await;
    app.reaches("on").await;
    let pass = app.client.get(program).await.ok();
    let (url, token) = (pass["url"].as_str(), pass["token"].as_str());
    let (url, token) = (url.expect("url"), token.expect("token"));

    let assistant = Assistant::at(url, token);
    assert_eq!(assistant.total("accounts_list", json!({})).await, 3);
    let refused = assistant.call("tags_create", json!({ "name": "no" })).await;
    let refused = refused.expect_err("it only reads");
    assert!(refused.contains("only read"), "{refused}");
    let refused = Assistant::at(url, "networthdb_app_guess");
    let refused = refused.call("accounts_list", json!({})).await;
    assert!(refused.is_err());

    let ask = async |path: &str, header: &str| {
        let address = url.trim_start_matches("http://");
        let stream = tokio::net::TcpStream::connect(address).await;
        let mut stream = stream.expect("connects");
        let request = format!(
            "GET {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\n{header}\r\n\
             Connection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.expect("sent");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.expect("answers");
        answer.split(' ').nth(1).expect("a status").to_owned()
    };
    let here = format!("Host: {}", url.trim_start_matches("http://"));
    assert_eq!(ask("/api/v1/accounts", &here).await, "200");
    // Mail passwords, backups and the server behind the app are not for programs.
    for path in [
        "/api/v1/sources",
        "/api/v1/backup/export",
        "/api/auth/me",
        "/device",
    ] {
        assert_eq!(ask(path, &here).await, "404", "{path}");
    }
    // A page in a browser that found the address.
    assert_eq!(ask("/api/v1/accounts", "Host: evil.example").await, "403");
    let origin = format!("{here}\r\nOrigin: https://evil.example");
    assert_eq!(ask("/api/v1/accounts", &origin).await, "403");

    // A connection from before does not outlive the token.
    let address = url.trim_start_matches("http://");
    let mut open = tokio::net::TcpStream::connect(address)
        .await
        .expect("connects");
    let request =
        format!("GET /api/v1/tags HTTP/1.1\r\nAuthorization: Bearer {token}\r\n{here}\r\n\r\n");
    open.write_all(request.as_bytes()).await.expect("sent");
    let mut answer = [0; 4096];
    let count = open.read(&mut answer).await.expect("an answer");
    assert!(answer[..count].starts_with(b"HTTP/1.1 200"));

    // A new token replaces the old one at once.
    let write = json!({ "access": "write" });
    app.client.json("PUT", program, write).await.ok();
    let _ = open.write_all(request.as_bytes()).await;
    let rest = open.read(&mut answer).await.unwrap_or(0);
    assert_eq!(rest, 0, "the old connection is closed");
    assert_eq!(ask("/api/v1/accounts", &here).await, "401");

    app.client.delete(program).await.ok();
    let refused = assistant.call("accounts_list", json!({})).await;
    assert!(refused.is_err());
    server.database.drop().await;
}

async fn wait_for(first: &App, second: &App, owner: &Owner) {
    let (first, second) = (at_app(owner, first), at_app(owner, second));
    for _ in 0..200 {
        if first.everything().await == second.everything().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(first.everything().await, second.everything().await);
}

/// The app and the server stop anywhere before a request arrives.
#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn lost_requests_lose_nothing() {
    break_everywhere(false).await;
}

/// The server does what was asked, and the app never hears of it.
#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn lost_answers_lose_nothing() {
    break_everywhere(true).await;
}

/// Turns encryption on and off, breaks the line after one request, two and so on, and starts the
/// app again.
async fn break_everywhere(loses_answer: bool) {
    let server = Server::start().await;
    let (owner, before) = rich_owner(&server).await;
    let mut app = App::install(&server, &owner.client).await;
    let mut steps = [1, 1];
    while steps.iter().any(|step| *step > 0) {
        break_turn(&mut app, &mut steps[0], loses_answer, true).await;
        assert_eq!(at_app(&owner, &app).everything().await, before);
        assert_eq!(count(&server, "transactions").await, 0);
        break_turn(&mut app, &mut steps[1], loses_answer, false).await;
        assert_eq!(owner.everything().await, before);
        assert_eq!(count(&server, "sealed_records").await, 0);
        let sources = owner.client.get("/api/v1/sources").await.ok();
        assert_eq!(sources["items"][0]["label"], "Mail");
    }
    server.database.drop().await;
}

async fn break_turn(app: &mut App, step: &mut usize, loses_answer: bool, is_on: bool) {
    let goal = if is_on { "on" } else { "off" };
    app.line.break_after(*step, loses_answer);
    let turn = async |app: &App| {
        if is_on {
            let key = app.recovery_key().await;
            let body = json!({ "recoveryKey": key });
            app.client.post("/device/encryption", body).await
        } else {
            app.client.delete("/device/encryption").await
        }
    };
    turn(app).await;
    for _ in 0..500 {
        let is_broken = app.line.is_broken.load(Ordering::SeqCst);
        let status = app.client.get("/device/encryption").await.body;
        if is_broken || status["data"]["state"] == goal {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let was_broken = app.line.is_broken.load(Ordering::SeqCst);
    app.stop().await;
    app.line.repair();
    app.restart().await;
    // When it broke before anything began, the person asks again.
    let state = app.status().await["state"].clone();
    if state == if is_on { "off" } else { "on" } {
        turn(app).await.ok();
    }
    app.reaches(goal).await;
    *step = if was_broken && *step > 0 {
        *step + 1
    } else {
        0
    };
}
