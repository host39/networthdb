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
use crate::routes::tests::{Assistant, BACKUP_PASSWORD, Owner, count, export, id, restore};

const PDF: &[u8] =
    include_bytes!("../../../../packages/statements/tests/fixtures/files/onecard.pdf");

/// Changes the answer to a request for a path.
type Lie = Arc<dyn Fn(&str, &mut StatusCode, &mut Value) + Send + Sync>;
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
    /// Simulates losing the connection immediately after a successful operation.
    offline_after: Arc<Mutex<Option<&'static str>>>,
    /// Simulates a successful connection with no fetched key history.
    omit_retired: Arc<AtomicBool>,
    /// What went through it.
    sent: Arc<Mutex<Vec<Sent>>>,
    /// What a server that somebody took over says instead.
    lie: Arc<Mutex<Option<Lie>>>,
    /// The path of the requests that such a server keeps and refuses.
    refuses: Arc<Mutex<Option<&'static str>>>,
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
        let sent = (path.clone(), body.to_vec());
        self.sent.lock().expect("the lock").push(sent);
        if *self.refuses.lock().expect("the lock") == Some(path.as_str()) {
            let answer = json!({ "error": "Not now.", "code": "VAULT_CHANGED" });
            return (StatusCode::CONFLICT, axum::Json(answer)).into_response();
        }
        let response = next.run(Request::from_parts(parts, body.into())).await;
        if left == 1 {
            return broken();
        }
        if response.status().is_success()
            && self
                .offline_after
                .lock()
                .expect("the lock")
                .take_if(|after| *after == path)
                .is_some()
        {
            self.is_broken.store(true, Ordering::SeqCst);
        }
        if path == "/api/auth/vault/retired"
            && response.status().is_success()
            && self.omit_retired.load(Ordering::SeqCst)
        {
            return axum::Json(json!({ "items": [], "total": 0 })).into_response();
        }
        let lie = self.lie.lock().expect("the lock").clone();
        let Some(lie) = lie else {
            return response;
        };
        let mut status = response.status();
        let body = response.into_body().collect().await.expect("the body");
        let body = body.to_bytes();
        let Ok(mut answer) = serde_json::from_slice(&body) else {
            return (status, body).into_response();
        };
        lie(&path, &mut status, &mut answer);
        (status, axum::Json(answer)).into_response()
    }

    fn says(&self, lie: impl Fn(&str, &mut StatusCode, &mut Value) + Send + Sync + 'static) {
        *self.lie.lock().expect("the lock") = Some(Arc::new(lie));
        self.sent.lock().expect("the lock").clear();
    }

    fn is_honest(&self) {
        *self.lie.lock().expect("the lock") = None;
        *self.refuses.lock().expect("the lock") = None;
    }

    /// Whether the text went through it since the server lies.
    fn has_sent(&self, text: &str) -> bool {
        let sent = self.sent.lock().expect("the lock");
        let has = |body: &[u8]| body.windows(text.len()).any(|part| part == text.as_bytes());
        sent.iter()
            .any(|(path, body)| path.contains(text) || has(body))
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

    /// Waits until something goes wrong, and answers what.
    async fn problem(&self) -> String {
        for _ in 0..200 {
            if let Some(problem) = self.status().await["problem"].as_str() {
                return problem.to_owned();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no problem");
    }

    /// The person says that they turned encryption off.
    async fn believe_off(&self) {
        let path = "/device/encryption/believe-off";
        self.client.post(path, json!({})).await.ok();
        assert_eq!(self.status().await["state"], "off");
    }

    /// Waits until the app believes no other key any more.
    async fn settles(&self, kid: &str) {
        let folder = self.folder.path().join("accounts");
        for _ in 0..200 {
            let files = std::fs::read_dir(&folder).expect("the folder");
            let settled = files
                .map(|file| file.expect("a file").path())
                .filter(|path| path.to_string_lossy().ends_with(".settled.json"))
                .any(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains(kid)));
            if settled {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the app still believes other keys");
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

async fn statement_pdf(client: &Client) -> Vec<u8> {
    let accounts = client.get("/api/v1/accounts").await.ok();
    let accounts = accounts["items"].as_array().expect("items").iter();
    let mut card = accounts.filter(|account| account["accountType"] == "credit_card");
    let card = id(card.next_back().expect("the card"));
    let statements = format!("/api/v1/accounts/{card}/statements");
    let overview = client.get(&statements).await.ok();
    let file = format!("{statements}/{}/files/pdf", id(&overview["statements"][0]));
    let response = client.get(&file).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    response.bytes
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn an_encrypted_device_backup_restores_on_another_server() {
    let source = Server::start().await;
    let (owner, before) = rich_owner(&source).await;
    let app = App::install(&source, &owner.client).await;
    app.turn_on().await;
    app.reaches("on").await;
    assert_eq!(count(&source, "transactions").await, 0);
    let archive = export(&app.client).await;

    let destination = Server::start().await;
    let client = destination.sign_up("recipient").await;
    restore(&client, &archive, BACKUP_PASSWORD, false)
        .await
        .ok();
    let mut restored = owner;
    restored.client = client;
    assert_eq!(restored.everything().await, before);
    assert_eq!(statement_pdf(&restored.client).await, PDF);

    destination.database.drop().await;
    source.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn ledger_reads_have_the_same_contract_on_server_and_device() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let category = owner.category("Eating", None).await;
    let tag = owner
        .client
        .post("/api/v1/tags", json!({ "name": "trip" }))
        .await
        .ok();
    let tag = id(&tag);
    let mut meal = owner.payment("2024-06-02", 150, &owner.expense);
    meal["description"] = json!("Lunch 100%");
    meal["categoryId"] = json!(category);
    meal["tagIds"] = json!([tag]);
    let meal = owner.add(meal).await;

    let mut other = owner.payment("2024-06-04", 200, &owner.expense);
    other["description"] = json!("Lunch 100 trays");
    owner.add(other).await;

    let system = owner.client.get("/api/v1/accounts/system").await.ok();
    let revenue = system["items"]
        .as_array()
        .expect("system accounts")
        .iter()
        .find(|account| account["accountType"] == "revenue")
        .expect("revenue account");
    owner
        .add(json!({
            "date": "2024-06-03",
            "amount": 75,
            "sourceAccountId": id(revenue),
            "destinationAccountId": owner.bank,
            "description": "Reimbursement",
        }))
        .await;

    let ledger = format!("/api/v1/accounts/{}/transactions", owner.bank);
    let combined = format!(
        "{ledger}?from=2024-06-01&to=2024-06-30&word=LUNCH&counterpartAccountId={}\
         &categoryId={category}&tagId={tag}&amountMin=150&amountMax=200",
        owner.expense
    );
    let check = async |client: &Client| {
        let page = client.get(&format!("{ledger}?limit=1&offset=1")).await.ok();
        assert_eq!(page["total"], 3);
        assert_eq!(page["items"][0]["description"], "Reimbursement");
        for uri in [
            combined.as_str(),
            "/api/v1/transactions?word=LUNCH%20100%25",
        ] {
            let response = client.get(uri).await.ok();
            assert_eq!(response["total"], 1, "{uri}");
            assert_eq!(response["items"][0]["id"], meal["id"], "{uri}");
        }
        let summary = client
            .get(&format!("{ledger}/summary?from=2024-06-02&to=2024-06-04"))
            .await
            .ok();
        assert_eq!(
            summary,
            json!({
                "from": "2024-06-02", "to": "2024-06-04", "opening": 0, "closing": -275,
                "amountCredit": 75, "amountDebit": 350, "transactionCount": 3,
            })
        );
        let balance = client
            .get(&format!("{ledger}/balance?on=2024-06-03"))
            .await
            .ok();
        assert_eq!(balance["balance"], -75);
    };

    check(&owner.client).await;
    let app = App::install(&server, &owner.client).await;
    app.turn_on().await;
    app.reaches("on").await;
    check(&app.client).await;
    server.database.drop().await;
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
    assert_eq!(statement_pdf(&second.client).await, PDF);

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
    second.line.sent.lock().expect("the lock").clear();
    let (status, body) = second.unlock("recovery_key", &key).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "ENCRYPTION_KEY_CHANGED");
    writes_nothing_to(&second).await;
    assert!(!second.line.has_sent("/api/v1/encryption"));
    let body = json!({ "kind": "recovery_key", "secret": key });
    second
        .client
        .post("/device/encryption/unlock/approve-key", body)
        .await
        .ok();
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

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn turning_encryption_back_on_elsewhere_requires_consent() {
    let server = Server::start().await;
    let (owner, before) = rich_owner(&server).await;
    let mut first = App::install(&server, &owner.client).await;
    let key = first.turn_on().await;
    first.reaches("on").await;

    let second = App::install(&server, &owner.client).await;
    let (status, body) = second.unlock("recovery_key", &key).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    second.reaches("on").await;
    first.stop().await;
    second.client.delete("/device/encryption").await.ok();
    second.reaches("off").await;
    let new_key = second.turn_on().await;
    assert_ne!(key, new_key);
    second.reaches("on").await;

    first.restart().await;
    first.line.sent.lock().expect("the lock").clear();
    let (status, body) = first.unlock("recovery_key", &new_key).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "ENCRYPTION_KEY_CHANGED");
    writes_nothing_to(&first).await;
    assert!(!first.line.has_sent("/api/v1/encryption"));

    let body = json!({ "kind": "recovery_key", "secret": new_key });
    first
        .client
        .post("/device/encryption/unlock/approve-key", body)
        .await
        .ok();
    first.reaches("on").await;
    assert_eq!(at_app(&owner, &first).everything().await, before);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn interrupted_key_rotation_keeps_local_changes_without_retired_keys_from_server() {
    let server = Server::start().await;
    let (owner, _) = rich_owner(&server).await;
    let mut app = App::install(&server, &owner.client).await;
    app.turn_on().await;
    app.reaches("on").await;

    let key = app.recovery_key().await;
    app.line.omit_retired.store(true, Ordering::SeqCst);
    *app.line.offline_after.lock().expect("the lock") = Some("/api/auth/vault/rotate");
    let body = json!({ "recoveryKey": key });
    app.client
        .json("PUT", "/device/encryption/key", body)
        .await
        .ok();
    assert!(app.line.is_broken.load(Ordering::SeqCst));

    app.client
        .post("/api/v1/tags", json!({ "name": "Changed while offline" }))
        .await
        .ok();
    let everything = at_app(&owner, &app).everything().await;
    assert!(app.status().await["unsent"].as_u64().unwrap_or_default() > 0);
    app.restart().await;
    assert_eq!(at_app(&owner, &app).everything().await, everything);

    app.line.repair();
    app.restart().await;
    app.reaches("on").await;
    assert!(app.line.has_sent("/api/auth/vault/retired"));
    assert_eq!(at_app(&owner, &app).everything().await, everything);

    let other = App::install(&server, &owner.client).await;
    let (status, body) = other.unlock("recovery_key", &key).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    other.reaches("on").await;
    assert_eq!(at_app(&owner, &other).everything().await, everything);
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
    let address = app.folder.path().join("accounts").join("program.sock");
    assert!(url.starts_with("unix:///"));

    let assistant = Assistant::at(url, token);
    assert_eq!(assistant.total("accounts_list", json!({})).await, 3);
    let refused = assistant.call("tags_create", json!({ "name": "no" })).await;
    let refused = refused.expect_err("it only reads");
    assert!(refused.contains("only read"), "{refused}");
    let refused = Assistant::at(url, "networthdb_app_guess");
    let refused = refused.call("accounts_list", json!({})).await;
    assert!(refused.is_err());

    let ask = async |path: &str, header: &str| {
        let stream = tokio::net::UnixStream::connect(&address).await;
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
    let here = "Host: localhost";
    assert_eq!(ask("/api/v1/accounts", here).await, "200");
    // Mail passwords, backups and the server behind the app are not for programs.
    for path in [
        "/api/v1/sources",
        "/api/v1/backup/export",
        "/api/auth/me",
        "/device",
    ] {
        assert_eq!(ask(path, here).await, "404", "{path}");
    }
    // A page in a browser that found the address.
    assert_eq!(ask("/api/v1/accounts", "Host: evil.example").await, "403");
    let origin = format!("{here}\r\nOrigin: https://evil.example");
    assert_eq!(ask("/api/v1/accounts", &origin).await, "403");

    // A connection from before does not outlive the token.
    let mut open = tokio::net::UnixStream::connect(&address)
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
    assert_eq!(ask("/api/v1/accounts", here).await, "401");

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
    } else if !is_on && state == "unproven" {
        // The app never heard that the key is gone, so it asks.
        app.believe_off().await;
    }
    app.reaches(goal).await;
    *step = if was_broken && *step > 0 {
        *step + 1
    } else {
        0
    };
}

const VAULT: &str = "/api/auth/vault";
const STATUS: &str = "/api/v1/encryption";

fn has_no_vault(path: &str, status: &mut StatusCode, answer: &mut Value) {
    if path == VAULT {
        *status = StatusCode::NOT_FOUND;
        *answer = json!({ "error": "There is no vault.", "code": "VAULT_MISSING" });
    } else if path == "/api/auth/vault/retired" {
        *answer = json!({ "items": [], "total": 0 });
    }
}

/// What the person writes stays on the device or is refused, and never reaches the server.
async fn writes_nothing_to(app: &App) {
    let secret = json!({ "name": "a secret" });
    let refused = app.client.post("/api/v1/tags", secret).await;
    assert!(!refused.status.is_success(), "{}", refused.body);
    assert!(!app.line.has_sent("a secret"));
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn a_server_that_lies_gets_nothing_to_read() {
    let server = Server::start().await;
    let (owner, before) = rich_owner(&server).await;
    let mut app = App::install(&server, &owner.client).await;
    let sign_in = json!({ "username": "Owner", "credentialRequest": "" });
    let login = "/api/auth/opaque/login/start";
    app.client.post(login, sign_in.clone()).await;
    let key = app.turn_on().await;
    app.reaches("on").await;

    // It refuses the session, but would read the request.
    app.line.says(|path, status, answer| {
        if path == "/api/auth/me" {
            *status = StatusCode::UNAUTHORIZED;
            *answer = json!({ "error": "Sign in.", "code": "UNAUTHORIZED" });
        }
    });
    app.restart().await;
    writes_nothing_to(&app).await;

    // It names another account, which is not encrypted.
    app.line.says(|path, status, answer| {
        if path == "/api/auth/me" {
            answer["data"]["id"] = json!(uuid::Uuid::now_v7());
        }
        has_no_vault(path, status, answer);
    });
    app.restart().await;
    assert_eq!(app.status().await["state"], "unproven");
    writes_nothing_to(&app).await;

    // It says that only the key is left to delete. The proof of that would end encryption.
    app.line.says(|path, _, answer| {
        if path == STATUS {
            answer["data"]["phase"] = json!("opened");
        }
    });
    app.restart().await;
    app.reaches("turning_off").await;
    assert_eq!(app.status().await["isElsewhere"], true);
    writes_nothing_to(&app).await;
    assert!(!app.line.has_sent("disable"));

    // It says that its plaintext is still the right one.
    app.line.says(|path, _, answer| {
        if path == STATUS {
            answer["data"]["phase"] = Value::Null;
        }
    });
    app.restart().await;
    assert!(app.problem().await.contains("Nothing was sent"));
    assert!(!app.line.has_sent("/seal"));
    assert_eq!(at_app(&owner, &app).everything().await, before);

    // Signing out does not make the device forget it.
    // The server does not hear of it, which keeps the session for later.
    app.line.is_broken.store(true, Ordering::SeqCst);
    app.client.post("/api/auth/logout", json!({})).await;
    app.line.repair();
    app.line.says(has_no_vault);
    app.restart().await;
    app.client.post(login, sign_in).await;
    assert_eq!(app.status().await["state"], "unproven");
    writes_nothing_to(&app).await;
    app.line.is_honest();
    app.restart().await;
    assert_eq!(app.status().await["state"], "locked");

    // Nor does it take a device that has the key to know that the account is encrypted.
    let mut other = App::install(&server, &owner.client).await;
    assert_eq!(other.status().await["state"], "locked");
    other.line.says(has_no_vault);
    other.restart().await;
    assert_eq!(other.status().await["state"], "unproven");
    writes_nothing_to(&other).await;
    other.line.is_honest();
    other.restart().await;
    let (status, body) = other.unlock("recovery_key", &key).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    server.database.drop().await;
}

/// A server can refuse the end of a key, keep it, and show it months later.
#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn an_end_that_the_server_kept_is_a_question() {
    const DISABLE: &str = "/api/v1/encryption/disable";
    let server = Server::start().await;
    let (owner, before) = rich_owner(&server).await;
    let app = App::install(&server, &owner.client).await;
    let key = app.turn_on().await;
    app.reaches("on").await;
    let kid = owner.client.get(STATUS).await.ok()["kid"].clone();

    app.line.says(|_, _, _| {});
    *app.line.refuses.lock().expect("the lock") = Some(DISABLE);
    app.client.delete("/device/encryption").await.ok();
    app.problem().await;
    assert_eq!(app.status().await["state"], "turning_off");
    let sent = app.line.sent.lock().expect("the lock").clone();
    let kept = sent.iter().find(|(path, _)| path == DISABLE);
    let kept: Value = serde_json::from_slice(&kept.expect("an end").1).expect("json");
    app.line.is_honest();

    // The person stays with encryption after all.
    let stay = "/device/encryption/stay-on";
    app.client.post(stay, json!({})).await.ok();
    app.reaches("on").await;
    assert_eq!(count(&server, "transactions").await, 0);
    assert_eq!(at_app(&owner, &app).everything().await, before);

    let end = json!({ "kid": kid, "epoch": kept["epoch"], "seal": kept["retiredSeal"] });
    app.line.says(move |path, status, answer| {
        has_no_vault(path, status, answer);
        if path == "/api/auth/vault/retired" {
            *answer = json!({ "items": [end], "total": 1 });
        }
    });
    let mut app = app;
    app.restart().await;
    assert_eq!(app.status().await["state"], "unproven");
    writes_nothing_to(&app).await;
    app.restart().await;
    assert_eq!(app.status().await["state"], "unproven");

    // The key is still here once the server shows the vault again.
    app.line.is_honest();
    app.reaches("on").await;
    assert_eq!(at_app(&owner, &app).everything().await, before);

    // A real end asks nothing here, and once on every other device.
    let mut other = App::install(&server, &owner.client).await;
    other.unlock("recovery_key", &key).await;
    other.reaches("on").await;
    app.client.delete("/device/encryption").await.ok();
    app.reaches("off").await;
    other.restart().await;
    assert_eq!(other.status().await["state"], "unproven");
    writes_nothing_to(&other).await;
    other.believe_off().await;
    assert_eq!(at_app(&owner, &other).everything().await, before);
    other.restart().await;
    assert_eq!(other.status().await["state"], "off");
    server.database.drop().await;
}

async fn run(server: &Server, statements: &'static str) {
    let done = sqlx::raw_sql(statements)
        .execute(&server.database.pool)
        .await;
    done.expect(statements);
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn a_restored_server_gets_back_what_it_lost() {
    let server = Server::start().await;
    let (owner, _) = rich_owner(&server).await;
    let mut app = App::install(&server, &owner.client).await;
    let key = app.turn_on().await;
    app.reaches("on").await;
    let copy = "CREATE TABLE old_records AS TABLE sealed_records;
         CREATE TABLE old_files AS TABLE sealed_files;
         CREATE TABLE old_accounts AS TABLE sealed_accounts";
    run(&server, copy).await;
    let there = at_app(&owner, &app);
    there
        .add(there.payment("2024-07-01", 700, &there.expense))
        .await;
    let tags = app.client.get("/api/v1/tags").await.ok();
    let tag = format!("/api/v1/tags/{}", id(&tags["items"][0]));
    app.client.delete(&tag).await;
    app.reaches("on").await;
    let everything = at_app(&owner, &app).everything().await;

    let restore = "DELETE FROM sealed_records;
         INSERT INTO sealed_records SELECT * FROM old_records;
         DELETE FROM sealed_files;
         INSERT INTO sealed_files SELECT * FROM old_files;
         UPDATE sealed_accounts AS now SET version = old.version FROM old_accounts AS old
         WHERE old.user_id = now.user_id";
    run(&server, restore).await;
    app.restart().await;
    app.reaches("on").await;
    assert_eq!(at_app(&owner, &app).everything().await, everything);
    let other = App::install(&server, &owner.client).await;
    other.unlock("recovery_key", &key).await;
    other.reaches("on").await;
    wait_for(&app, &other, &owner).await;
    assert_eq!(at_app(&owner, &app).everything().await, everything);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn a_replaced_key_opens_nothing_new() {
    let server = Server::start().await;
    let (owner, _) = rich_owner(&server).await;
    let mut app = App::install(&server, &owner.client).await;
    app.turn_on().await;
    app.reaches("on").await;
    run(&server, "CREATE TABLE old_records AS TABLE sealed_records").await;
    let key = app.recovery_key().await;
    let body = json!({ "recoveryKey": key });
    let replaced = app.client.json("PUT", "/device/encryption/key", body).await;
    replaced.ok();
    app.reaches("on").await;
    let mut kid = None;
    while kid.is_none() {
        // Nothing yet while a record still has the old key.
        let new = "SELECT max(kid) FROM sealed_records
             WHERE NOT EXISTS (SELECT FROM sealed_records JOIN old_records USING (kid))";
        let new = sqlx::query_scalar(new).fetch_one(&server.database.pool);
        kid = new.await.expect("a key");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let kid: String = kid.expect("a key");
    app.settles(&kid).await;
    let everything = at_app(&owner, &app).everything().await;

    let forge = "UPDATE sealed_accounts SET version = version + 1;
         UPDATE sealed_records AS now SET kid = old.kid, sealed = old.sealed,
           version = (SELECT version FROM sealed_accounts)
         FROM old_records AS old
         WHERE old.id = now.id AND old.kind = now.kind AND now.kind = 3";
    run(&server, forge).await;
    app.restart().await;
    app.problem().await;
    assert_eq!(at_app(&owner, &app).everything().await, everything);
    server.database.drop().await;
}
