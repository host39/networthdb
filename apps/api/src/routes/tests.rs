//! The API on Postgres with a signed-in owner. The amounts of the dashboard, the statement and the
//! balances are those of the Node app's own tests (`docs/parity.md`).

use std::convert::Infallible;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::StatusCode;
use axum::http::header::CONTENT_DISPOSITION;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{StreamExt, stream};
use networthdb_backup::EncryptedZip;
use networthdb_core::domains::mail::entities::SyncJob;
use networthdb_core::domains::mail::repositories::SyncJobRepository;
use networthdb_core::ports::archive::ArchiveFormat;
use networthdb_core::{Clock, SystemClock, UserId};
use networthdb_database::repositories::SqlxSyncJobRepository;
use rsauth::vault;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::config::AppConfig;
use crate::helpers::testing::{Client, Server, TestResponse, config};

const MISSING: &str = "0190a0a0-0000-7000-8000-000000000000";

#[derive(Clone)]
pub struct Owner {
    pub client: Client,
    pub bank: String,
    other_bank: String,
    unknown: String,
    revenue: String,
    pub expense: String,
}

fn file_field(name: &str) -> String {
    format!("--edge\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\r\n")
}

pub fn id(value: &Value) -> String {
    value["id"].as_str().expect("id").to_owned()
}

fn bank(name: &str) -> Value {
    json!({
        "accountType": "bank",
        "bank": name,
        "openingDate": "2020-01-01",
        "accountNumber": "1111111111",
    })
}

impl Owner {
    pub async fn new(server: &Server, username: &str) -> Self {
        let client = server.sign_up(username).await;
        let first = client.post("/api/v1/accounts", bank("HDFC")).await.ok();
        let second = client.post("/api/v1/accounts", bank("ICICI")).await.ok();
        let system = client.get("/api/v1/accounts/system").await.ok();
        let system = |kind: &str| {
            let items = system["items"].as_array().expect("items");
            let found = items.iter().find(|item| item["accountType"] == kind);
            id(found.expect("system account"))
        };
        Self {
            bank: id(&first),
            other_bank: id(&second),
            unknown: system("unknown"),
            revenue: system("revenue"),
            expense: system("expense"),
            client,
        }
    }

    fn path(&self, rest: &str) -> String {
        format!("/api/v1/accounts/{}/{rest}", self.bank)
    }

    pub async fn category(&self, name: &str, parent: Option<&str>) -> String {
        let body = json!({ "name": name, "parentId": parent });
        id(&self.client.post("/api/v1/categories", body).await.ok())
    }

    pub fn payment(&self, date: &str, amount: i64, target: &str) -> Value {
        json!({
            "date": date,
            "amount": amount,
            "sourceAccountId": self.bank,
            "destinationAccountId": target,
            "description": "Payment",
        })
    }

    pub async fn add(&self, body: Value) -> Value {
        self.client
            .post(&self.path("transactions"), body)
            .await
            .ok()
    }

    async fn balance(&self, on: &str) -> Value {
        let uri = self.path(&format!("transactions/balance?on={on}"));
        self.client.get(&uri).await.ok()["balance"].take()
    }

    async fn upload(&self, name: &str, period: &str, content: &str) -> (StatusCode, Value) {
        self.upload_to(&self.bank, name, period, content.as_bytes())
            .await
    }

    pub async fn upload_to(
        &self,
        account: &str,
        name: &str,
        period: &str,
        content: &[u8],
    ) -> (StatusCode, Value) {
        let head = file_field(name);
        let tail = format!(
            "\r\n--edge\r\nContent-Disposition: form-data; name=\"period\"\r\n\r\n\
             {period}\r\n--edge\r\nContent-Disposition: form-data; name=\"openingBalance\"\r\n\r\n\
             \r\n--edge--\r\n"
        );
        let body = [head.as_bytes(), content, tail.as_bytes()].concat();
        let kind = "multipart/form-data; boundary=edge";
        let uri = format!("/api/v1/accounts/{account}/statements");
        let response = self.client.call("POST", &uri, kind, Body::from(body)).await;
        (response.status, response.body)
    }

    async fn transactions(&self, account: &str) -> Value {
        let uri = format!("/api/v1/accounts/{account}/transactions");
        self.client.get(&uri).await.ok()["total"].take()
    }
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn the_dashboard_matches_the_node_app() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let food = owner.category("Eating", None).await;
    let groceries = owner.category("Weekly shop", Some(&food)).await;
    let salary = owner.category("Wages", None).await;

    let mut spend = owner.payment("2024-06-10", 10000, &owner.expense);
    spend["categoryId"] = json!(food);
    spend["subcategoryId"] = json!(groceries);
    owner.add(spend).await;
    owner
        .add(owner.payment("2024-06-11", 2000, &owner.unknown))
        .await;
    let income = json!({
        "date": "2024-06-12",
        "amount": 50000,
        "sourceAccountId": owner.revenue,
        "destinationAccountId": owner.bank,
        "description": "Salary",
        "categoryId": salary,
    });
    owner.add(income).await;
    owner
        .add(owner.payment("2024-06-13", 1000, &owner.other_bank))
        .await;

    let june = "/api/v1/dashboard?from=2024-06-01&to=2024-06-30";
    let bounded = owner.client.get(june).await.ok();
    let cashflow = &bounded["cashflow"];
    assert_eq!(cashflow["spend"], 12000);
    assert_eq!(cashflow["income"], 50000);
    assert_eq!(cashflow["net"], 38000);
    assert_eq!(cashflow["transfer"], 1000);
    assert_eq!(cashflow["uncategorizedSpend"], 2000);
    assert_eq!(cashflow["unknownCounterpart"], 2000);
    assert_eq!(bounded["bucket"], "day");
    let amounts = |list: &str| -> Vec<(Value, Value)> {
        let items = bounded[list].as_array().expect("list").iter();
        items
            .map(|item| (item["name"].clone(), item["amount"].clone()))
            .collect()
    };
    assert_eq!(
        amounts("spendByCategory"),
        [
            (json!("Eating"), json!(10000)),
            (json!("Uncategorized"), json!(2000))
        ]
    );
    assert!(amounts("spendBySubcategory").contains(&(json!("Weekly shop"), json!(10000))));
    assert_eq!(bounded["netWorth"]["opening"], 0);
    assert_eq!(bounded["netWorth"]["closing"], 38000);

    let search = async |query: &str| {
        let path = format!("/api/v1/transactions?{query}");
        let found = owner.client.get(&path).await.ok();
        let amounts = found["items"].as_array().expect("list").iter();
        amounts
            .map(|item| item["amount"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(search("uncategorizedSpend=true").await, [2000]);
    let unknown = format!("counterpartAccountId={}", owner.unknown);
    assert_eq!(search(&unknown).await, [2000]);
    assert_eq!(search("limit=2").await, [1000, 50000]);

    let unbounded = owner.client.get("/api/v1/dashboard").await.ok();
    assert_eq!(unbounded["cashflow"], bounded["cashflow"]);
    assert_eq!(unbounded["from"], "2024-06-10");

    let inverted = "/api/v1/dashboard?from=2024-06-30&to=2024-06-01";
    let response = owner.client.get(inverted).await;
    assert_eq!(response.body["error"], "Date range is invalid.");
    response.refused(StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn accounts_keep_what_a_patch_leaves_out() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let uri = format!("/api/v1/accounts/{}", owner.bank);
    let patch = json!({ "passwords": ["one"], "closingDate": "2024-07-01", "variant": "Joint" });
    let patched = owner.client.json("PATCH", &uri, patch).await.ok();
    assert_eq!(patched["passwords"], json!(["one"]));
    assert_eq!(patched["accountNumber"], "1111111111");
    assert_eq!(patched["variant"], "Joint");
    let patch = json!({ "closingDate": null });
    let patched = owner.client.json("PATCH", &uri, patch).await.ok();
    assert_eq!(patched["closingDate"], Value::Null);
    assert_eq!(patched["passwords"], json!(["one"]));

    owner
        .add(owner.payment("2024-06-10", 500, &owner.expense))
        .await;
    let sorted = "/api/v1/accounts?sort=currentBalance&direction=asc";
    let listed = owner.client.get(sorted).await.ok();
    assert_eq!(listed["total"], 2);
    assert_eq!(listed["items"][0]["currentBalance"], -500);
    assert_eq!(listed["items"][0]["hasPasswords"], true);
    assert_eq!(listed["items"][0].get("passwords"), None);

    let response = owner.client.delete(&uri).await;
    assert_eq!(response.status, StatusCode::NO_CONTENT);
    let response = owner.client.get(&uri).await;
    response.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn credit_cards_get_the_name_in_their_catalog() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let mut card = bank("hdfc");
    card["accountType"] = json!("credit_card");
    card["variant"] = json!("regalia-gold");
    let created = owner.client.post("/api/v1/accounts", card).await.ok();
    assert_eq!(created["label"], "Regalia Gold");
    let uri = format!("/api/v1/accounts/{}", id(&created));
    for (patch, label) in [
        (json!({ "variant": "another" }), "HDFC Bank Credit Card"),
        (json!({ "bank": "Example" }), "Example (another)"),
        (json!({ "bank": "HDFC", "variant": "swiggy" }), "Swiggy"),
        (json!({ "accountType": "bank" }), "HDFC (swiggy)"),
    ] {
        let patched = owner.client.json("PATCH", &uri, patch).await.ok();
        assert_eq!(patched["label"], label);
    }

    let catalog = "/api/v1/credit-cards/catalog";
    let cards = owner.client.get(catalog).await.ok();
    assert_eq!(cards["total"], 27);
    assert_eq!(cards["items"][1]["displayName"], "Easy Shopping");
    let tagged = owner.client.get(&format!("{catalog}?tag=rupay")).await.ok();
    assert!(tagged["total"].as_u64() < cards["total"].as_u64());
    let all = owner.client.get(&format!("{catalog}/bulk")).await.ok();
    let easy = owner.client.get(&format!("{catalog}/bob/easy")).await.ok();
    assert_eq!(all["items"][1], easy);
    assert_eq!(easy["benefits"][0]["slot"], "fees.joining");
    let slot = "/api/v1/credit-cards/benefits/fees.joining";
    let joining = owner.client.get(slot).await.ok();
    assert_eq!(joining["items"][1]["benefit"], easy["benefits"][0]);
    for missing in [
        format!("{catalog}/bob/none"),
        slot.replace("joining", "none"),
    ] {
        let response = owner.client.get(&missing).await;
        response.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    }
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn owners_never_see_each_other() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let intruder = Owner::new(&server, "intruder").await;
    let transaction = owner
        .add(owner.payment("2024-06-10", 500, &owner.expense))
        .await;
    owner
        .client
        .post("/api/v1/tags", json!({ "name": "trip" }))
        .await
        .ok();

    let gone = |response: crate::helpers::testing::TestResponse| {
        response.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    };
    let theirs = &intruder.client;
    let account = format!("/api/v1/accounts/{}", owner.bank);
    gone(theirs.get(&account).await);
    gone(
        theirs
            .json("PATCH", &account, json!({ "bank": "Mine" }))
            .await,
    );
    gone(theirs.delete(&account).await);
    gone(theirs.get(&owner.path("transactions")).await);
    gone(theirs.get(&owner.path("statements")).await);
    gone(
        theirs
            .post(&owner.path("transaction-imports"), json!({}))
            .await,
    );
    let foreign = intruder.path(&format!("transactions/{}", id(&transaction)));
    gone(theirs.delete(&foreign).await);
    gone(
        theirs
            .json(
                "PUT",
                &foreign,
                intruder.payment("2024-06-10", 1, &intruder.expense),
            )
            .await,
    );
    let payment = intruder.payment("2024-06-10", 1, &owner.bank);
    let response = theirs.post(&intruder.path("transactions"), payment).await;
    assert!(response.status.is_client_error(), "{}", response.body);
    assert_eq!(theirs.get("/api/v1/tags").await.ok()["total"], 0);
    assert_eq!(
        theirs.get("/api/v1/dashboard").await.ok()["cashflow"]["spend"],
        0
    );
    assert_eq!(owner.balance("2024-06-30").await, -500);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn batches_belong_to_an_import() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let import = owner
        .client
        .post(&owner.path("transaction-imports"), json!({}))
        .await
        .ok();
    let batch = |import: &str| {
        json!({
            "importId": import,
            "items": [
                owner.payment("2024-06-10", 100, &owner.expense),
                owner.payment("2024-06-11", 20, &owner.expense),
            ],
        })
    };
    let uri = owner.path("transactions/batch");
    let added = owner.client.post(&uri, batch(&id(&import))).await.ok();
    assert_eq!(added["total"], 2);
    assert_eq!(added["items"][0]["importId"], import["id"]);
    assert_eq!(added["items"][0]["destination"]["accountType"], "expense");
    let response = owner.client.post(&uri, batch(MISSING)).await;
    response.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    assert_eq!(owner.balance("2024-06-10").await, -100);
    assert_eq!(owner.balance("2024-06-30").await, -120);

    let summary = "transactions/summary?from=2024-06-11&to=2024-06-30";
    let summary = owner.client.get(&owner.path(summary)).await.ok();
    assert_eq!(
        summary,
        json!({
            "from": "2024-06-11", "to": "2024-06-30", "opening": -100, "closing": -120,
            "amountCredit": 0, "amountDebit": 20, "transactionCount": 1,
        })
    );
    let page = owner
        .client
        .get(&owner.path("transactions?limit=1"))
        .await
        .ok();
    assert_eq!(
        (&page["total"], &page["items"][0]["amount"]),
        (&json!(2), &json!(20))
    );
    let response = owner.client.get(&owner.path("transactions?limit=0")).await;
    response.refused(StatusCode::BAD_REQUEST, "VALIDATION_ERROR");

    let mut update = owner.payment("2024-06-10", 7, &owner.expense);
    update["id"] = added["items"][0]["id"].clone();
    update["updatedAt"] = added["items"][0]["updatedAt"].clone();
    let mut unknown = update.clone();
    unknown["id"] = json!(MISSING);
    let response = owner
        .client
        .json("PUT", &uri, json!({ "items": [update, unknown] }))
        .await;
    response.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    let updated = owner
        .client
        .json("PUT", &uri, json!({ "items": [update.clone()] }))
        .await
        .ok();
    assert_eq!(updated["updated"], 1);
    let response = owner
        .client
        .json("PUT", &uri, json!({ "items": [update] }))
        .await;
    response.refused(StatusCode::UNPROCESSABLE_ENTITY, "STALE");
    let stale_id = id(&added["items"][0]);
    let response = owner
        .client
        .post(
            &owner.path("transactions/batch/delete"),
            json!({ "ids": [stale_id], "versions": { (stale_id): added["items"][0]["updatedAt"] } }),
        )
        .await;
    response.refused(StatusCode::UNPROCESSABLE_ENTITY, "STALE");
    assert_eq!(owner.balance("2024-06-30").await, -27);
    let ids = json!({ "ids": [added["items"][1]["id"]] });
    let deleted = owner
        .client
        .post(&owner.path("transactions/batch/delete"), ids)
        .await
        .ok();
    assert_eq!(deleted["deleted"], 1);

    let uri = owner.path(&format!("transaction-imports/{}", id(&import)));
    assert_eq!(
        owner.client.delete(&uri).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(owner.balance("2024-06-30").await, 0);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn statements_enter_the_ledger_once() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let csv = "Date,Description,Ref,Credited,Debited\n\
               2024-06-01,Salary,R1,1000.00,\n\
               2024-06-15,\"Rent, June\",,,400.50\n";
    let (status, body) = owner.upload("june.csv", "2024-06", csv).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["items"][0]["transactions"], 2);
    assert_eq!(body["items"][0]["statement"]["transactionsSynced"], true);
    assert_eq!(owner.balance("2024-06-30").await, 59950);
    let (status, body) = owner.upload("again.csv", "2024-06", csv).await;
    assert_eq!(
        (status, &body["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("STATEMENT_FILE_EXISTS")
        )
    );
    let (status, _) = owner.upload("notes.txt", "2024-07", "hello").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = owner.upload("broken.pdf", "2024-08", "%PDF-1.7").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let huge = csv.replace("1000.00", "99999999999999.00");
    let (status, body) = owner.upload("huge.csv", "2024-08", &huge).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"], "Amount is too large.");
    let (_, body) = owner.upload("august.csv", "2024-08", "Other,columns").await;
    assert_eq!(body["items"][0]["transactions"], 0);

    let overview = owner.client.get(&owner.path("statements")).await.ok();
    assert_eq!(
        overview["coveredMonths"],
        json!(["2024-06-01", "2024-08-01"])
    );
    assert_eq!(overview["gaps"][0]["from"], "2024-07-01");
    assert_eq!(overview["gaps"][0]["to"], "2024-07-31");
    let statement = &overview["statements"][0];
    let format = statement["files"][0]["format"].as_str().expect("format");
    let uri = owner.path(&format!("statements/{}/files/{format}", id(statement)));
    let file = owner.client.get(&uri).await;
    assert_eq!(file.bytes, csv.as_bytes());
    assert!(
        file.headers[CONTENT_DISPOSITION]
            .to_str()
            .expect("text")
            .contains("attachment")
    );

    let listed = owner.client.get(&owner.path("transactions")).await.ok();
    let salary = owner.path(&format!("transactions/{}", id(&listed["items"][1])));
    owner.client.delete(&salary).await;
    assert_eq!(owner.balance("2024-06-30").await, -40050);
    let sync = owner.path(&format!("statements/{}/sync", id(statement)));
    assert_eq!(
        owner.client.post(&sync, json!({})).await.ok()["transactions"],
        2
    );
    assert_eq!(owner.balance("2024-06-30").await, 59950);
    assert_eq!(
        owner.client.get(&owner.path("transactions")).await.ok()["total"],
        2
    );
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn files_of_banks_fill_their_statement() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let banks = owner.client.get("/api/v1/accounts/banks").await.ok();
    assert_eq!(banks["total"], 29);
    let mut card = bank("OneCard");
    card["accountType"] = json!("credit_card");
    let locked = id(&owner
        .client
        .post("/api/v1/accounts", card.clone())
        .await
        .ok());
    card["passwords"] = json!(["example"]);
    let card = id(&owner.client.post("/api/v1/accounts", card).await.ok());

    let pdf = include_bytes!("../../../../packages/statements/tests/fixtures/files/onecard.pdf");
    let (status, body) = owner.upload_to(&locked, "a.pdf", "", pdf).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = owner.upload_to(&card, "a.pdf", "", pdf).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let item = &body["items"][0];
    assert_eq!(item["transactions"], 5);
    let statement = &item["statement"];
    assert_eq!(statement["period"], "2021-08");
    assert_eq!(statement["from"], "2021-08-01");
    assert_eq!(statement["to"], "2021-08-31");
    assert_eq!(statement["approximate"], false);
    assert_eq!(statement["openingBalance"], -500_000);
    assert_eq!(statement["closingBalance"], -188_000);
    assert_eq!(owner.transactions(&card).await, 5);

    let (status, body) = owner.upload_to(&card, "scan.csv", "", b"Other").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["field"], "period");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn the_statement_of_a_year_replaces_its_months() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let mut card = bank("ICICI");
    card["accountType"] = json!("credit_card");
    let icici = &id(&owner.client.post("/api/v1/accounts", card).await.ok());
    let month = "\"Transaction Details:\"\n\
        Date,Sr.No.,Transaction Details,Reward Point Header,Intl.Amount,Amount(in Rs)\n\
        28/03/2026,1,Inside the year,0,0,10.00\n\
        02/04/2026,2,After the year,0,0,20.00\n";
    let (status, body) = owner
        .upload_to(icici, "march.csv", "2026-03", month.as_bytes())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["items"][0]["transactions"], 2);
    let empty = month.replace("Date,", "Day,");
    let (status, body) = owner
        .upload_to(icici, "empty.csv", "2026", empty.as_bytes())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["items"][0]["transactions"], 0);
    let uri = format!("/api/v1/accounts/{icici}/statements");
    let listed = owner.client.get(&uri);
    let listed = listed.await.ok();
    let march = listed["statements"].as_array().expect("statements").iter();
    let march = march
        .filter(|statement| statement["period"] == "2026-03")
        .map(id)
        .next()
        .expect("march");
    let sync = format!("/api/v1/accounts/{icici}/statements/{march}/sync");
    owner.client.post(&sync, json!({})).await.ok();
    assert_eq!(
        owner.transactions(icici).await,
        2,
        "an empty year hides nothing"
    );

    let years = include_bytes!("../../../../packages/statements/tests/fixtures/files/icici.zip");
    let (status, _) = owner.upload_to(icici, "years.zip", "2025", years).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = owner.upload_to(icici, "years.zip", "", years).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let items = body["items"].as_array().expect("items").iter();
    let periods: Vec<_> = items
        .map(|item| (&item["statement"]["period"], &item["transactions"]))
        .collect();
    assert_eq!(
        periods,
        [
            (&json!("FY22-2023"), &json!(4)),
            (&json!("FY25-2026"), &json!(4))
        ]
    );
    assert_eq!(owner.transactions(icici).await, 4 + 4 + 1);
    let (status, body) = owner.upload_to(icici, "years.zip", "", years).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "STATEMENT_FILE_EXISTS");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn rules_change_new_and_old_transactions() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let food = owner.category("Eating", None).await;
    let old = owner
        .add(owner.payment("2024-06-01", 5, &owner.expense))
        .await;
    assert_eq!(old["category"], Value::Null);

    let group = owner
        .client
        .post("/api/v1/rule-groups", json!({ "title": "All" }))
        .await
        .ok();
    let rule = json!({
        "groupId": group["id"],
        "title": "Payments are food",
        "when": { "op": "and", "items": [{ "type": "description_contains", "value": "PAY" }] },
        "actions": [{ "type": "set_category", "categoryId": food }],
    });
    let rule = owner.client.post("/api/v1/rules", rule).await.ok();
    let new = owner
        .add(owner.payment("2024-06-02", 5, &owner.expense))
        .await;
    assert_eq!(new["category"]["name"], "Eating");

    let uri = format!("/api/v1/rules/{}", id(&rule));
    let apply = format!("{uri}/apply");
    let preview = owner
        .client
        .post(&apply, json!({ "dryRun": true }))
        .await
        .ok();
    assert_eq!(
        (&preview["matched"], &preview["mutated"]),
        (&json!(2), &json!(1))
    );
    let applied = owner.client.post(&apply, json!({})).await.ok();
    assert_eq!(applied["mutated"], 1);
    let again = format!("/api/v1/rule-groups/{}/apply", id(&group));
    assert_eq!(
        owner.client.post(&again, json!({})).await.ok()["mutated"],
        0
    );

    let filter = owner.path(&format!("transactions?categoryId={food}"));
    assert_eq!(owner.client.get(&filter).await.ok()["total"], 2);
    let sample = owner.payment("2024-06-02", 5, &owner.expense);
    let test = owner.client.post(&format!("{uri}/test"), sample).await.ok();
    assert_eq!(test["matched"], true);
    assert_eq!(test["actions"], rule["actions"]);
    let draft = json!({
        "when": rule["when"],
        "actions": [{ "type": "delete_transaction" }],
        "transaction": owner.payment("2024-06-02", 5, &owner.expense),
    });
    let test = owner.client.post("/api/v1/rules/test", draft).await.ok();
    assert_eq!(test["matched"], true);
    assert_eq!(test["actions"][0]["type"], "delete_transaction");

    let broken = json!({ "when": { "type": "no_such_trigger" } });
    let response = owner.client.json("PATCH", &uri, broken).await;
    response.refused(StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    let kept = owner
        .client
        .json("PATCH", &uri, json!({ "active": false }))
        .await
        .ok();
    assert_eq!(kept["when"], rule["when"]);
    let new = owner
        .add(owner.payment("2024-06-03", 5, &owner.expense))
        .await;
    assert_eq!(new["category"], Value::Null);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn settings_are_replaced_whole() {
    let server = Server::start().await;
    let client = server.sign_up("owner").await;
    let uri = "/api/v1/settings";
    assert_eq!(client.get(uri).await.ok(), json!({}));
    client
        .json("PUT", uri, json!({ "theme": "dark", "page": 1 }))
        .await
        .ok();
    client
        .json("PUT", uri, json!({ "theme": "light" }))
        .await
        .ok();
    assert_eq!(client.get(uri).await.ok(), json!({ "theme": "light" }));
    let large = json!({ "text": "x".repeat(20_000) });
    let response = client.json("PUT", uri, large).await;
    response.refused(StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    server.database.drop().await;
}

/// A Thunderbird profile with the mails of a card.
fn profile_with_mails() -> tempfile::TempDir {
    let shared = tempfile::tempdir().expect("a folder");
    let folder = shared.path().join("home/Mail/Local Folders");
    std::fs::create_dir_all(&folder).expect("folders");
    let pdf = include_bytes!("../../../../packages/statements/tests/fixtures/files/onecard.pdf");
    let mail = |subject: &str, content: &[u8]| {
        format!(
            "From - Thu Sep 02 10:00:00 2021\r\nFrom: Cards <cards@bank.example>\r\n\
             Subject: {subject}\r\nDate: Thu, 2 Sep 2021 10:00:00 +0530\r\n\
             Content-Type: application/pdf; name=\"statement.pdf\"\r\n\
             Content-Disposition: attachment; filename=\"statement.pdf\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{}\r\n\r\n",
            STANDARD.encode(content)
        )
    };
    let mails = [mail("Your card bill", pdf), mail("Lunch", b"%PDF-1.7")];
    std::fs::write(folder.join("Bank"), mails.concat()).expect("written");
    std::fs::write(folder.join("Bank.msf"), "").expect("written");
    shared
}

impl Owner {
    pub async fn card(&self, password: &str) -> String {
        let mut card = bank("OneCard");
        card["accountType"] = json!("credit_card");
        card["passwords"] = json!([password]);
        card["mail"] = json!({
            "subjects": ["card bill"],
            "fromAddresses": ["bank.example"],
        });
        id(&self.client.post("/api/v1/accounts", card).await.ok())
    }

    async fn ended(&self, job: &str) -> Value {
        for _ in 0..200 {
            let job = self.client.get(&format!("/api/v1/jobs/{job}")).await.ok();
            if job["finishedAt"] != Value::Null {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the job does not end");
    }

    async fn sync_mail(&self, account: &str) -> Value {
        let uri = format!("/api/v1/accounts/{account}/statements/sync");
        let job = self.client.post(&uri, json!({})).await.ok();
        self.ended(&id(&job)).await
    }

    async fn pending_mail(&self, account: &str) -> Value {
        let uri = format!("/api/v1/accounts/{account}/statements/mail");
        self.client.get(&uri).await.ok()
    }

    async fn approve_mail(&self, account: &str, mail: &str) -> TestResponse {
        let uri = format!("/api/v1/accounts/{account}/statements/mail/{mail}");
        self.client.post(&uri, json!({})).await
    }
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn mail_sources_never_show_their_password() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let mut source = json!({
        "label": "Home",
        "settings": { "kind": "imap", "host": "mail.example", "username": "someone" },
    });
    let refused = owner.client.post("/api/v1/sources", source.clone()).await;
    assert_eq!(refused.body["field"], "password");
    source["settings"]["password"] = json!("mail password");
    let created = owner.client.post("/api/v1/sources", source.clone()).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let created = created.ok();
    assert_eq!(
        created["settings"],
        json!({
            "kind": "imap",
            "host": "mail.example",
            "port": 993,
            "username": "someone",
            "folder": "INBOX",
        })
    );

    let uri = format!("/api/v1/sources/{}", id(&created));
    source["settings"]["password"] = Value::Null;
    source["label"] = json!("Work");
    let updated = owner.client.json("PUT", &uri, source.clone()).await.ok();
    assert_eq!(updated["label"], "Work");
    source["settings"]["host"] = json!("elsewhere.example");
    let moved = owner.client.json("PUT", &uri, source).await;
    assert_eq!(moved.body["field"], "password");

    let profile = json!({
        "label": "Mail program",
        "settings": { "kind": "thunderbird", "profile": "home" },
    });
    let refused = owner.client.post("/api/v1/sources", profile).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);

    let stranger = server.sign_up("stranger").await;
    let refused = stranger.delete(&uri).await;
    refused.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    assert_eq!(stranger.get("/api/v1/sources").await.ok()["total"], 0);
    assert_eq!(
        owner.client.delete(&uri).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(owner.client.get("/api/v1/sources").await.ok()["total"], 0);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn reports_use_the_callers_local_day() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    owner
        .add(owner.payment("2030-01-02", 250, &owner.expense))
        .await;
    let client = &owner.client;
    for (day, balance) in [("2030-01-01", 0), ("2030-01-02", -250)] {
        let query = format!("today={day}");
        let accounts = client.get(&format!("/api/v1/accounts?{query}")).await.ok();
        let account = accounts["items"]
            .as_array()
            .expect("items")
            .iter()
            .find(|row| row["id"] == owner.bank)
            .expect("account");
        assert_eq!(account["currentBalance"], balance);
        let summary = client
            .get(&owner.path(&format!("transactions/summary?{query}")))
            .await
            .ok();
        assert_eq!(summary["to"], day);
        assert_eq!(summary["closing"], balance);
        let dashboard = client.get(&format!("/api/v1/dashboard?{query}")).await.ok();
        assert_eq!(dashboard["to"], day);
    }
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn the_mail_runner_cancels_a_job_for_a_disabled_owner() {
    let shared = profile_with_mails();
    let server = Server::start_with(AppConfig {
        thunderbird: Some(shared.path().to_owned()),
        ..config()
    })
    .await;
    let admin = Owner::new(&server, "admin").await;
    let disabled = Owner::new(&server, "disabled").await;
    let source = json!({
        "label": "Mail program",
        "settings": { "kind": "thunderbird", "profile": "home" },
    });
    for owner in [&admin, &disabled] {
        owner
            .client
            .post("/api/v1/sources", source.clone())
            .await
            .ok();
    }
    let card = disabled
        .card("example")
        .await
        .parse::<uuid::Uuid>()
        .expect("account id");
    let user: uuid::Uuid = sqlx::query_scalar("SELECT user_id FROM accounts WHERE id = $1")
        .bind(card)
        .fetch_one(&server.database.pool)
        .await
        .expect("owner");
    admin
        .client
        .json(
            "PATCH",
            &format!("/api/admin/users/{user}"),
            json!({ "disabled": true }),
        )
        .await
        .ok();
    let jobs = SqlxSyncJobRepository::new(server.database.pool.clone());
    let user = UserId::new(user);
    let queued = SyncJob::new(user, card, SystemClock.now());
    jobs.insert(&queued)
        .await
        .expect("queued before the runner woke");
    let admin_card = admin.card("example").await;
    admin.sync_mail(&admin_card).await;
    let job = jobs
        .get(user, queued.id)
        .await
        .expect("read job")
        .expect("job");
    assert_eq!(job.status.as_str(), "cancelled");
    assert_eq!(job.report.read, 0);
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn statements_arrive_from_mail_once() {
    let shared = profile_with_mails();
    let server = Server::start_with(AppConfig {
        thunderbird: Some(shared.path().to_owned()),
        ..config()
    })
    .await;
    let owner = Owner::new(&server, "owner").await;
    let (card, locked) = (owner.card("example").await, owner.card("other").await);
    let start = format!("/api/v1/accounts/{card}/statements/sync");
    let refused = owner.client.post(&start, json!({})).await;
    assert_eq!(refused.body["error"], "Add a mail source first.");
    let source = json!({
        "label": "Mail program",
        "settings": { "kind": "thunderbird", "profile": "home" },
    });
    owner.client.post("/api/v1/sources", source).await.ok();

    let first = owner.sync_mail(&card).await;
    assert_eq!(first["status"], "completed", "{first}");
    let report = &first["report"];
    assert_eq!(
        (&report["found"], &report["pending"]),
        (&json!(1), &json!(1))
    );
    let pending = owner.pending_mail(&card).await;
    assert_eq!(pending["total"], 1);
    assert_eq!(pending["items"][0]["sender"], "cards@bank.example");
    let mail = id(&pending["items"][0]);
    assert_eq!(owner.transactions(&card).await, 0);

    let second = owner.sync_mail(&card).await;
    assert_eq!(second["report"]["found"], 0, "{second}");
    // Changed rules can match mails that were read before.
    let rules = json!({ "mail": { "subjects": ["bill"], "fromAddresses": ["bank.example"] } });
    let account = format!("/api/v1/accounts/{card}");
    owner.client.json("PATCH", &account, rules).await.ok();
    let third = owner.sync_mail(&card).await;
    let report = &third["report"];
    assert_eq!(
        (&report["known"], &report["pending"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(owner.pending_mail(&card).await["total"], 1);
    assert_eq!(owner.transactions(&card).await, 0);
    assert_eq!(owner.approve_mail(&card, &mail).await.ok()["total"], 1);
    assert_eq!(owner.pending_mail(&card).await["total"], 0);
    let uri = format!("/api/v1/accounts/{card}/statements");
    let statements = owner.client.get(&uri).await.ok();
    assert_eq!(statements["statements"][0]["period"], "2021-08");
    assert_eq!(owner.transactions(&card).await, 5);

    // As a server leaves it that stops in the middle of a job.
    let sql = "UPDATE sync_jobs SET status = 'running', finished_at = NULL
               WHERE created_at = (SELECT max(created_at) FROM sync_jobs)";
    server.database.execute(sql).await;
    let refused = owner.client.post(&start, json!({})).await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "SYNC_ACTIVE");
    let other = owner.sync_mail(&locked).await;
    assert_eq!(owner.ended(&id(&third)).await["status"], "completed");
    assert_eq!(other["status"], "completed");
    assert_eq!(other["report"]["pending"], 1);
    let pending = owner.pending_mail(&locked).await;
    let mail = id(&pending["items"][0]);
    let refused = owner.approve_mail(&locked, &mail).await;
    assert_eq!(
        refused.body["error"],
        "None of the account's passwords opens this file."
    );
    refused.refused(StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    assert_eq!(owner.pending_mail(&locked).await["total"], 1);
    assert_eq!(owner.transactions(&locked).await, 0);

    let cancel = format!("/api/v1/jobs/{}/cancel", id(&other));
    assert_eq!(
        owner.client.post(&cancel, json!({})).await.ok()["status"],
        "completed"
    );
    let stranger = server.sign_up("stranger").await;
    let refused = stranger.post(&cancel, json!({})).await;
    refused.refused(StatusCode::NOT_FOUND, "ENTITY_NOT_FOUND");
    assert_eq!(owner.client.get("/api/v1/jobs").await.ok()["total"], 4);
    server.database.drop().await;
}

pub(super) const BACKUP_PASSWORD: &str = "a long password";

const FORM: &str = "multipart/form-data; boundary=edge";
const RESTORE: &str = "/api/v1/backup/restore";

fn restore_form(file: &[u8], password: &str, replace: bool) -> Vec<u8> {
    let tail = format!(
        "\r\n--edge\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\n{password}\
         \r\n--edge\r\nContent-Disposition: form-data; name=\"replace\"\r\n\r\n{replace}\
         \r\n--edge--\r\n"
    );
    [file_field("backup.zip").as_bytes(), file, tail.as_bytes()].concat()
}

/// Sends it again while another test restores: the process does one at a time.
async fn when_free(send: impl AsyncFn() -> TestResponse) -> TestResponse {
    loop {
        let response = send().await;
        if response.body["code"] != "RESTORE_BUSY" {
            return response;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

pub(super) async fn restore(
    client: &Client,
    file: &[u8],
    password: &str,
    replace: bool,
) -> TestResponse {
    let form = restore_form(file, password, replace);
    when_free(async || {
        let body = Body::from(form.clone());
        client.call("POST", RESTORE, FORM, body).await
    })
    .await
}

pub async fn export(client: &Client) -> Vec<u8> {
    let body = json!({ "password": BACKUP_PASSWORD });
    let response = client.post("/api/v1/backup/export", body).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    response.bytes
}

impl Owner {
    /// All that the API says about the owner's records.
    pub async fn everything(&self) -> Vec<Value> {
        let accounts = self.client.get("/api/v1/accounts").await.ok();
        let accounts = accounts["items"].as_array().expect("items").iter();
        let mut uris: Vec<String> = accounts
            .flat_map(|account| {
                let account = format!("/api/v1/accounts/{}", id(account));
                ["", "/transactions", "/statements"].map(|rest| format!("{account}{rest}"))
            })
            .collect();
        uris.extend(
            [
                "accounts",
                "accounts/system",
                "categories",
                "tags",
                "rule-groups",
                "settings",
            ]
            .map(|rest| format!("/api/v1/{rest}")),
        );
        let groups = self.client.get("/api/v1/rule-groups").await.ok();
        let groups = groups["items"].as_array().expect("items").iter();
        uris.extend(groups.map(|group| format!("/api/v1/rules?groupId={}", id(group))));
        let mut everything = Vec::new();
        for uri in uris {
            everything.push(self.client.get(&uri).await.ok());
        }
        everything
    }
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn a_backup_brings_everything_back() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let food = owner.category("Eating", None).await;
    let lunch = owner.category("Lunch", Some(&food)).await;
    let tag = owner.client.post("/api/v1/tags", json!({ "name": "trip" }));
    let tag = id(&tag.await.ok());
    let mut payment = owner.payment("2024-06-01", 500, &owner.expense);
    payment["categoryId"] = json!(food);
    payment["subcategoryId"] = json!(lunch);
    payment["tagIds"] = json!([tag]);
    let payment = owner.add(payment).await;
    let group = json!({ "title": "All" });
    let group = owner.client.post("/api/v1/rule-groups", group).await.ok();
    let rule = json!({
        "groupId": group["id"],
        "title": "Food",
        "when": { "op": "and", "items": [{ "type": "description_contains", "value": "PAY" }] },
        "actions": [{ "type": "set_category", "categoryId": food }],
    });
    owner.client.post("/api/v1/rules", rule).await.ok();
    let settings = json!({ "settings": { "period": "2024" } });
    owner
        .client
        .json("PUT", "/api/v1/settings", settings)
        .await
        .ok();
    let card = owner.card("example").await;
    let pdf = include_bytes!("../../../../packages/statements/tests/fixtures/files/onecard.pdf");
    owner.upload_to(&card, "a.pdf", "", pdf).await;
    let before = owner.everything().await;

    let short = json!({ "password": "short" });
    let refused = owner.client.post("/api/v1/backup/export", short).await;
    assert_eq!(refused.body["field"], "password");
    let backup = export(&owner.client).await;

    let transaction = owner.path(&format!("transactions/{}", id(&payment)));
    owner.client.delete(&transaction).await.ok();
    owner.category("Travel", None).await;
    let changed = owner.everything().await;
    assert_ne!(before, changed);
    let refused = restore(&owner.client, &backup, BACKUP_PASSWORD, false).await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "RESTORE_REPLACES_RECORDS");
    let refused = restore(&owner.client, &backup, "another password", true).await;
    assert_eq!(refused.body["field"], "password");
    let cut = &backup[..backup.len() / 2];
    let refused = restore(&owner.client, cut, BACKUP_PASSWORD, true).await;
    assert_eq!(refused.body["error"], "This file is not a backup.");
    let partial = without_files(&backup).await;
    let refused = restore(&owner.client, &partial, BACKUP_PASSWORD, true).await;
    assert_eq!(refused.body["error"], "This backup is damaged.");
    assert_eq!(owner.everything().await, changed);

    let stranger = server.sign_up("stranger").await;
    let refused = restore(&stranger, &backup, BACKUP_PASSWORD, false).await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "RECORDS_TAKEN");
    assert_eq!(owner.everything().await, changed);

    let restored = restore(&owner.client, &backup, BACKUP_PASSWORD, true).await;
    assert_eq!(
        restored.ok(),
        json!({ "accounts": 3, "transactions": 6, "statements": 1, "files": 1 })
    );
    assert_eq!(owner.everything().await, before);
    let statements = format!("/api/v1/accounts/{card}/statements");
    let overview = owner.client.get(&statements).await.ok();
    let file = format!("{statements}/{}/files/pdf", id(&overview["statements"][0]));
    assert_eq!(owner.client.get(&file).await.bytes, pdf);
    server.database.drop().await;
}

/// The guard reads a body before the route does, and has a limit of its own.
#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn large_bodies_get_in() {
    const LARGE: usize = 3 * 1024 * 1024;
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let mut tag = json!({ "name": "trip" }).to_string();
    tag.push_str(&" ".repeat(LARGE));
    let kind = "application/json";
    let made = owner.client.call("POST", "/api/v1/tags", kind, tag.into());
    made.await.ok();
    let (status, body) = owner
        .upload_to(&owner.bank, "large.csv", "2024-06", &vec![b' '; LARGE])
        .await;
    assert_ne!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    let refused = restore(&owner.client, &vec![0; LARGE], BACKUP_PASSWORD, true).await;
    assert_eq!(refused.body["error"], "This file is not a backup.");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn a_session_that_ends_during_an_upload_changes_nothing() {
    let server = Server::start().await;
    for uri in [RESTORE, "/api/v1/encryption/open"] {
        let client = server.sign_up(&uri.replace('/', "")).await;
        let mut start = restore_form(b"a backup", BACKUP_PASSWORD, true);
        let end = start.split_off(start.len() / 2);
        let (started, has_started) = oneshot::channel();
        let (go_on, may_go_on) = oneshot::channel::<()>();
        let start = stream::once(async {
            started.send(()).expect("the test waits");
            Bytes::from(start)
        });
        let end = stream::once(async {
            may_go_on.await.expect("the session has ended");
            Bytes::from(end)
        });
        let body = Body::from_stream(start.chain(end).map(Ok::<_, Infallible>));
        let device = client.clone();
        let upload = tokio::spawn(async move { device.call("POST", uri, FORM, body).await });
        has_started.await.expect("the guard let it in");
        let ended = client.post("/api/auth/logout", json!({})).await;
        assert!(ended.status.is_success(), "{}", ended.body);
        go_on.send(()).expect("the body goes on");
        let refused = upload.await.expect("an answer");
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn an_upload_reserves_only_its_owners_slot() {
    let server = Server::start().await;
    let owner = server.sign_up("owner").await;
    let peer = server.sign_up("peer").await;
    let backup = export(&peer).await;
    let (started, has_started) = oneshot::channel();
    let (finish, may_finish) = oneshot::channel();
    let start = stream::once(async {
        started.send(()).expect("upload observed");
        Bytes::from(file_field("backup.zip"))
    });
    let end = stream::once(async {
        may_finish.await.expect("upload released");
        Bytes::from_static(b"\r\n--edge--\r\n")
    });
    let body = Body::from_stream(start.chain(end).map(Ok::<_, Infallible>));
    let client = owner.clone();
    let upload = tokio::spawn(async move { client.call("POST", RESTORE, FORM, body).await });
    has_started.await.expect("first upload started");
    for _ in 0..2 {
        restore(&owner, &backup, BACKUP_PASSWORD, true)
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "UPLOAD_BUSY");
    }
    restore(&peer, &backup, BACKUP_PASSWORD, true).await.ok();
    finish.send(()).expect("upload released");
    upload.await.expect("request ended");
    let beyond_limit = "x".repeat(4097);
    let response = restore(&owner, &backup, &beyond_limit, true).await;
    assert_eq!(response.body["field"], "password");
    server.database.drop().await;
}

/// A backup whose records name a file that is not there.
async fn without_files(backup: &[u8]) -> Vec<u8> {
    let mut whole = EncryptedZip
        .open(BACKUP_PASSWORD, backup.to_vec())
        .await
        .expect("opens");
    let mut writer = EncryptedZip.create(BACKUP_PASSWORD);
    let mut partial = Vec::new();
    for name in ["manifest.json", "books.json"] {
        let content = whole.read(name).await.expect("read").expect("a file");
        partial.extend(writer.add(name.to_owned(), content).await.expect("added"));
    }
    partial.extend(writer.finish().await.expect("finished"));
    partial
}

/// An access token of `client`, for the MCP server.
async fn access_token(client: &Client, scopes: Value) -> (String, String) {
    let request = json!({ "name": "Assistant", "scopes": scopes, "expiresInDays": 1 });
    let created = client.post("/api/auth/tokens", request).await.ok();
    let token = created["token"].as_str().expect("token");
    (id(&created["accessToken"]), token.to_owned())
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn access_tokens_reach_what_their_scopes_say() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let (_, reads) = access_token(&owner.client, json!(["read"])).await;
    let (revoked, writes) = access_token(&owner.client, json!(["write"])).await;
    let reader = owner.client.with_token(reads);
    let writer = owner.client.with_token(writes);

    assert_eq!(reader.get("/api/v1/accounts").await.ok()["total"], 2);
    let tag = json!({ "name": "Trip" });
    let response = reader.post("/api/v1/tags", tag.clone()).await;
    response.refused(StatusCode::FORBIDDEN, "FORBIDDEN");
    writer.post("/api/v1/tags", tag).await.ok();
    let response = writer.get("/api/v1/tags").await;
    response.refused(StatusCode::FORBIDDEN, "FORBIDDEN");

    let password = json!({ "password": "correct horse battery" });
    for client in [&reader, &writer] {
        for path in [
            "/api/v1/sources",
            "/api/v1/settings",
            "/api/auth/tokens",
            "/api/auth/sessions",
        ] {
            let response = client.get(path).await;
            response.refused(StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
        }
        let export = client.post("/api/v1/backup/export", password.clone()).await;
        export.refused(StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
    }

    let revoke = format!("/api/auth/tokens/{revoked}");
    owner.client.delete(&revoke).await;
    let response = writer.post("/api/v1/tags", json!({ "name": "Late" })).await;
    response.refused(StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn program_account_responses_omit_statement_passwords() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let (_, reads) = access_token(&owner.client, json!(["read"])).await;
    let (_, writes) = access_token(&owner.client, json!(["write"])).await;
    let reader = owner.client.with_token(reads);
    let writer = owner.client.with_token(writes);
    let mut body = bank("HDFC");
    body["accountNumber"] = json!("5555555555");
    body["passwords"] = json!(["example password"]);
    let created = writer.post("/api/v1/accounts", body).await.ok();
    let path = format!("/api/v1/accounts/{}", id(&created));
    let patched = writer
        .json("PATCH", &path, json!({ "closingDate": "2030-01-01" }))
        .await
        .ok();
    let fetched = reader.get(&path).await.ok();
    for response in [created, patched, fetched] {
        assert_eq!(response["hasPasswords"], true);
        assert_eq!(response.get("passwords"), None);
    }
    let personal = owner.client.get(&path).await.ok();
    assert_eq!(personal["passwords"], json!(["example password"]));
    server.database.drop().await;
}

/// The MCP server, connected to the API over a socket.
pub struct Assistant(networthdb_mcp::Server);

impl Assistant {
    async fn new(server: &Server, token: &str) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0");
        let listener = listener.await.expect("port");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let app = server.app.clone();
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self::at(&address, token)
    }

    pub fn at(address: &str, token: &str) -> Self {
        let client = networthdb_mcp::Client::new(address, token).expect("client");
        Self(networthdb_mcp::Server::new(client))
    }

    pub async fn call(&self, name: &str, arguments: Value) -> Result<Value, String> {
        let params = json!({ "name": name, "arguments": arguments });
        let message = json!({ "id": 1, "method": "tools/call", "params": params });
        let answer = self.0.handle(&message).await.expect("answer");
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().expect("text");
        if result["isError"] == true {
            return Err(text.to_owned());
        }
        Ok(serde_json::from_str(text).unwrap_or(Value::Null))
    }

    /// The `data` of an answer.
    async fn data(&self, name: &str, arguments: Value) -> Value {
        let answer = self.call(name, arguments).await;
        answer.unwrap_or_else(|reason| panic!("{name}: {reason}"))["data"].take()
    }

    pub async fn total(&self, name: &str, arguments: Value) -> Value {
        let answer = self.call(name, arguments).await;
        answer.unwrap_or_else(|reason| panic!("{name}: {reason}"))["total"].take()
    }
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn the_mcp_tools_work_with_the_ledger() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let (_, token) = access_token(&owner.client, json!(["read", "write"])).await;
    let assistant = Assistant::new(&server, &token).await;

    let mut card = bank("HDFC");
    card["accountType"] = json!("credit_card");
    card["passwords"] = json!(["statement password"]);
    let account = assistant.data("accounts_create", card).await;
    assert_eq!(account["hasPasswords"], true);
    assert_eq!(account.get("passwords"), None);
    let account = id(&account);
    let closing = json!({ "id": account, "closingDate": "2030-01-01" });
    let patched = assistant.data("accounts_patch", closing).await;
    assert_eq!(patched["closingDate"], "2030-01-01");
    let got = assistant
        .data("accounts_get", json!({ "id": account }))
        .await;
    assert_eq!(got, patched);
    let closed = assistant.total("accounts_list", json!({ "q": "HDFC", "status": "all" }));
    assert_eq!(closed.await, 2);
    assert_eq!(assistant.total("accounts_system", json!({})).await, 4);
    let overview = assistant.data("accounts_metadata", json!({ "id": account }));
    assert_eq!(overview.await["statements"], json!([]));

    let food = json!({ "name": "Eating" });
    let food = id(&assistant.data("categories_create", food).await);
    let shop = json!({ "name": "Shop", "parentId": food });
    let shop = id(&assistant.data("categories_create", shop).await);
    let renamed = json!({ "id": shop, "name": "Groceries" });
    let renamed = assistant.data("categories_patch", renamed).await;
    assert_eq!(renamed["name"], "Groceries");
    let children = json!({ "parentId": food });
    assert_eq!(assistant.total("categories_list", children).await, 1);
    let tag = id(&assistant.data("tags_create", json!({ "name": "a" })).await);
    let renamed = json!({ "id": tag, "name": "Trip" });
    assistant.data("tags_patch", renamed).await;
    assert_eq!(assistant.total("tags_list", json!({ "q": "tri" })).await, 1);

    let with = |mut arguments: Value, more: Value| {
        let more = more.as_object().expect("arguments").clone();
        arguments.as_object_mut().expect("arguments").extend(more);
        arguments
    };
    let payment = owner.payment("2024-06-10", 10000, &owner.expense);
    let here = json!({ "id": owner.bank });
    let added = with(payment.clone(), here.clone());
    let added = id(&assistant.data("transactions_create", added).await);
    let changed = json!({ "id": owner.bank, "transactionId": added, "categoryId": food });
    let changed = with(payment.clone(), changed);
    let changed = assistant.data("transactions_patch", changed).await;
    assert_eq!(changed["category"]["name"], "Eating");
    let import = assistant.data("transactions_import_create", here.clone());
    let import = id(&import.await);
    let batch = json!({ "id": owner.bank, "importId": import, "items": [payment, payment] });
    assert_eq!(assistant.total("transactions_batch", batch).await, 2);
    let filter = json!({ "id": owner.bank, "categoryId": food, "amountMin": 1, "limit": 1 });
    let found = assistant.total("transactions_list", filter).await;
    assert_eq!(found, 1);
    let bulk = with(payment, json!({ "id": added, "tagIds": [tag] }));
    let bulk = json!({ "id": owner.bank, "items": [bulk] });
    assert_eq!(
        assistant.data("transactions_bulk", bulk).await["updated"],
        1
    );
    let june = json!({ "from": "2024-06-01", "to": "2024-06-30" });
    let summary = with(here.clone(), june.clone());
    let summary = assistant.data("transactions_summary", summary).await;
    assert_eq!(summary["closing"], -30000);
    let balance = with(here.clone(), json!({ "on": "2024-06-09" }));
    let balance = assistant.data("transactions_balance", balance).await;
    assert_eq!(balance["balance"], 0);
    let dashboard = assistant.data("dashboard_get", june).await;
    assert_eq!(dashboard["cashflow"]["spend"], 30000);

    let group = json!({ "title": "Rules" });
    let group = id(&assistant.data("rule_groups_create", group).await);
    let renamed = json!({ "id": group, "title": "Shops" });
    assistant.data("rule_groups_patch", renamed).await;
    let got = assistant.data("rule_groups_get", json!({ "id": group }));
    assert_eq!(got.await["title"], "Shops");
    assert_eq!(assistant.total("rule_groups_list", json!({})).await, 1);
    let rule = json!({
        "groupId": group,
        "title": "Payments",
        "when": { "type": "description_contains", "value": "pay" },
        "actions": [{ "type": "set_category", "categoryId": food }],
    });
    let rule = id(&assistant.data("rules_create", rule).await);
    let patch = json!({ "id": rule, "runOnCreate": false });
    let patched = assistant.data("rules_patch", patch).await;
    let got = assistant.data("rules_get", json!({ "id": rule })).await;
    assert_eq!(got, patched);
    let listed = assistant.total("rules_list", json!({ "groupId": group }));
    assert_eq!(listed.await, 1);
    let sample = owner.payment("2024-06-10", 1, &owner.expense);
    let sample = with(sample, json!({ "id": rule }));
    assert_eq!(assistant.data("rules_test", sample).await["matched"], true);
    let dry = json!({ "id": rule, "dryRun": true });
    assert_eq!(assistant.data("rules_apply", dry).await["mutated"], 3);
    let apply = json!({ "id": group });
    let applied = assistant.data("rule_groups_apply", apply).await;
    assert_eq!(applied["mutated"], 3);

    for (tool, arguments) in [
        ("rules_delete", json!({ "id": rule })),
        ("rule_groups_delete", json!({ "id": group })),
        ("tags_delete", json!({ "id": tag })),
        ("categories_delete", json!({ "id": food })),
        (
            "transactions_delete",
            json!({ "id": owner.bank, "transactionId": added }),
        ),
        (
            "transactions_import_delete",
            json!({ "id": owner.bank, "importId": import }),
        ),
        ("accounts_delete", json!({ "id": account })),
    ] {
        assert_eq!(assistant.call(tool, arguments).await, Ok(Value::Null));
    }
    assert_eq!(assistant.total("transactions_list", here).await, 0);
    let missing = assistant.call("rules_get", json!({ "id": rule })).await;
    assert!(missing.expect_err("gone").contains("not found"));
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn the_mcp_tools_follow_jobs_and_scopes() {
    let shared = profile_with_mails();
    let server = Server::start_with(AppConfig {
        thunderbird: Some(shared.path().to_owned()),
        ..config()
    })
    .await;
    let owner = Owner::new(&server, "owner").await;
    let (_, token) = access_token(&owner.client, json!(["read"])).await;
    let reader = Assistant::new(&server, &token).await;
    let card = owner.card("example").await;
    let start = json!({ "id": card });
    let refused = reader.call("statements_sync", start.clone()).await;
    assert!(refused.is_err(), "{refused:?}");
    let refused = reader.call("tags_create", json!({ "name": "Trip" })).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(reader.total("tags_list", json!({})).await, 0);

    let source = json!({
        "label": "Mail",
        "settings": { "kind": "thunderbird", "profile": "home" },
    });
    owner.client.post("/api/v1/sources", source).await.ok();
    let (_, token) = access_token(&owner.client, json!(["read", "write"])).await;
    let assistant = Assistant::new(&server, &token).await;
    let job = assistant.data("statements_sync", start.clone()).await;
    let job = json!({ "id": id(&job) });
    let ended = assistant.data("jobs_wait", job.clone()).await;
    assert_eq!(ended["status"], "completed", "{ended}");
    assert_eq!(assistant.data("jobs_get", job).await, ended);
    assert_eq!(assistant.total("jobs_list", json!({})).await, 1);
    assert_eq!(ended["report"]["pending"], 1);
    assert_eq!(assistant.total("transactions_list", start.clone()).await, 0);

    let pending = owner.pending_mail(&card).await;
    let mail = id(&pending["items"][0]);
    let uri = format!("/api/v1/accounts/{card}/statements/mail/{mail}");
    let program = owner.client.with_token(token);
    assert!(!program.post(&uri, json!({})).await.status.is_success());
    owner.approve_mail(&card, &mail).await.ok();
    assert_eq!(assistant.total("transactions_list", start).await, 5);

    let cards = assistant.total("credit_cards_catalog_list", json!({}));
    assert_eq!(cards.await, 27);
    let easy = json!({ "bank": "bob", "variant": "easy" });
    let easy = assistant.data("credit_cards_catalog_get", easy).await;
    assert_eq!(easy["displayName"], "Easy Shopping");
    let slot = json!({ "slot": "fees.joining" });
    let compared = assistant.total("credit_cards_benefits_get", slot).await;
    assert_eq!(compared, 27);
    let revoked = Assistant::new(&server, "rsauth_pat_revoked").await;
    let refused = revoked.call("tags_list", json!({})).await;
    let refused = refused.expect_err("no account");
    assert!(refused.contains("access token"), "{refused}");
    server.database.drop().await;
}

/// Turns the vault of a client on as an app does.
async fn create_vault(client: &Client) -> (vault::Keys, vault::Header) {
    let random = &mut vault::OsRandom;
    let keys = vault::Keys::generate(random);
    let recovery = vault::RecoveryKey::generate(random);
    let id = vault::new_id(random);
    let slot = keys.recovery(random, &id, "", &recovery).expect("slot");
    let next = client.get("/api/auth/vault/next").await.ok();
    let epoch = next["epoch"].as_i64().expect("epoch");
    let created = keys.create(vec![slot], epoch).expect("vault");
    let body = serde_json::to_value(&created).expect("json");
    client.post("/api/auth/vault", body).await.ok();
    (keys, created.header())
}

fn sealed(keys: &vault::Keys, base: i64, kind: i16, id: &str) -> Value {
    let kind_name = kind.to_string();
    let random = &mut vault::OsRandom;
    let envelope = keys
        .seal_json(random, "test", &kind_name, id, "{}")
        .expect("sealed");
    json!({ "base": base, "kind": kind, "id": id, "kid": envelope.kid, "sealed": envelope.sealed })
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn opening_encryption_renews_ids_that_another_backup_now_uses() {
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let client = &owner.client;
    owner
        .add(owner.payment("2024-06-01", 500, &owner.expense))
        .await;
    let (keys, header) = create_vault(client).await;
    client.post("/api/v1/encryption/seal", json!({})).await.ok();
    let backup = export(client).await;
    let rows: Vec<(uuid::Uuid, i16)> = sqlx::query_as(
        "SELECT id, 1::smallint FROM accounts UNION ALL SELECT id, 5::smallint FROM transactions",
    )
    .fetch_all(&server.database.pool)
    .await
    .expect("plaintext records");
    let changes: Vec<_> = rows
        .into_iter()
        .map(|(id, kind)| sealed(&keys, 0, kind, &id.to_string()))
        .collect();
    client
        .post("/api/v1/encryption/records", json!({ "changes": changes }))
        .await
        .ok();
    client
        .post("/api/v1/encryption/seal/finish", json!({}))
        .await
        .ok();

    let other = server.sign_up("other").await;
    restore(&other, &backup, BACKUP_PASSWORD, false).await.ok();
    let state = client.get("/api/v1/encryption").await.ok();
    let version = state["version"].as_i64().expect("version");
    let head = format!(
        "--edge\r\nContent-Disposition: form-data; name=\"version\"\r\n\r\n{version}\r\n\
         --edge\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\n{BACKUP_PASSWORD}\r\n\
         --edge\r\nContent-Disposition: form-data; name=\"sources\"\r\n\r\n{{\"sources\":[]}}\r\n"
    );
    let form = [
        head.as_bytes(),
        file_field("backup.zip").as_bytes(),
        &backup,
        b"\r\n--edge--\r\n",
    ]
    .concat();
    let opened = when_free(async || {
        client
            .call(
                "POST",
                "/api/v1/encryption/open",
                FORM,
                Body::from(form.clone()),
            )
            .await
    })
    .await;
    assert_eq!(opened.status, StatusCode::NO_CONTENT, "{}", opened.body);
    let disable = keys.disable(&header, None).expect("disable");
    client
        .post(
            "/api/v1/encryption/disable",
            serde_json::to_value(&disable).expect("json"),
        )
        .await
        .ok();
    let rows = client.get("/api/v1/transactions").await.ok();
    assert_eq!(rows["total"], 1);
    assert_eq!(rows["items"][0]["amount"], 500);
    assert_ne!(rows["items"][0]["source"]["id"], owner.bank);
    let rows = other.get("/api/v1/transactions").await.ok();
    assert_eq!(rows["total"], 1);
    assert_eq!(rows["items"][0]["source"]["id"], owner.bank);
    server.database.drop().await;
}

pub async fn count(server: &Server, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    let count = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
    count.fetch_one(&server.database.pool).await.expect("count")
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn disconnecting_during_disable_allows_encryption_to_restart() {
    const ENCRYPTION: &str = "/api/v1/encryption";
    const SEAL: &str = "/api/v1/encryption/seal";
    const DISABLE: &str = "/api/v1/encryption/disable";
    const VAULT_AND_PHASE: &str =
        "SELECT EXISTS (SELECT 1 FROM auth.vaults), (SELECT phase FROM sealed_accounts)";

    let server = Server::start().await;
    let pool = &server.database.pool;
    let client = server.sign_up("owner").await;
    let (keys, header) = create_vault(&client).await;
    client.post(SEAL, json!({})).await.ok();
    client.delete(SEAL).await.ok();
    let body = keys.disable(&header, None).expect("disable");
    let body = serde_json::to_value(body).expect("json");

    // Pause just as the disable transaction removes its opened marker.
    sqlx::raw_sql(
        "CREATE FUNCTION pause_disable() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           PERFORM pg_advisory_xact_lock(107);
           RETURN OLD;
         END;
         $$;
         CREATE TRIGGER pause_disable BEFORE DELETE ON sealed_accounts
         FOR EACH ROW EXECUTE FUNCTION pause_disable()",
    )
    .execute(pool)
    .await
    .expect("install the barrier");
    let mut barrier = pool.begin().await.expect("barrier transaction");
    sqlx::query("SELECT pg_advisory_xact_lock(107)")
        .execute(&mut *barrier)
        .await
        .expect("hold the barrier");
    let caller = client.clone();
    let request = tokio::spawn(async move { caller.post(DISABLE, body).await });
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory'
                   AND database = (SELECT oid FROM pg_database WHERE datname = current_database())
                   AND classid = 0 AND objid = 107 AND objsubid = 1 AND NOT granted)",
            )
            .fetch_one(pool)
            .await
            .expect("observe the blocked delete");
            if waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("disable reaches the barrier");
    let before_release: (bool, Option<String>) = sqlx::query_as(VAULT_AND_PHASE)
        .fetch_one(pool)
        .await
        .expect("read both states together");
    request.abort();
    assert!(matches!(request.await, Err(error) if error.is_cancelled()));
    barrier.commit().await.expect("let disable finish");

    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let status = client.get(ENCRYPTION).await.ok();
            if status["kid"].is_null() && status["phase"].is_null() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the disconnected request finishes disabling");
    assert_eq!(before_release, (true, Some("opened".to_owned())));

    create_vault(&client).await;
    client.post(SEAL, json!({})).await.ok();
    client
        .post("/api/v1/encryption/seal/finish", json!({}))
        .await
        .ok();
    let status = client.get(ENCRYPTION).await.ok();
    assert_eq!(status["phase"], "sealed");
    server.database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn an_encrypted_account_leaves_no_plaintext() {
    const RECORDS: &str = "/api/v1/encryption/records";
    let unprocessable = StatusCode::UNPROCESSABLE_ENTITY;
    let server = Server::start().await;
    let owner = Owner::new(&server, "owner").await;
    let other = Owner::new(&server, "other").await;
    other
        .add(other.payment("2024-06-01", 700, &other.expense))
        .await;
    let client = &owner.client;
    let payment = owner.payment("2024-06-01", 500, &owner.expense);
    let payment = id(&owner.add(payment).await);
    let source = json!({ "label": "Mail", "settings": {
        "kind": "imap", "host": "mail.example.com", "port": 993,
        "username": "me", "password": "mail password", "folder": "INBOX" } });
    let source = id(&client.post("/api/v1/sources", source).await.ok());
    let before = owner.everything().await;

    // Without a key there is nothing to seal with.
    let refused = client.post("/api/v1/encryption/seal", json!({})).await;
    refused.refused(unprocessable, "ENCRYPTION_OFF");
    let status = client.get("/api/v1/encryption").await.ok();
    let off = json!({ "kid": null, "phase": null, "version": 0 });
    assert_eq!(status, off);

    let (keys, header) = create_vault(client).await;
    for uri in ["accounts", "dashboard", "settings", "sources"] {
        let refused = client.get(&format!("/api/v1/{uri}")).await;
        refused.refused(unprocessable, "ENCRYPTION_REQUIRED");
    }
    let refused = client.post("/api/v1/tags", json!({ "name": "secret" }));
    refused.await.refused(unprocessable, "ENCRYPTION_REQUIRED");
    let started = client.post("/api/v1/encryption/seal", json!({})).await.ok();
    assert_eq!(
        started["sources"][0]["settings"]["password"],
        "mail password"
    );
    // The way in which an app fetches what it seals. Below it brings everything back.
    let backup = export(client).await;

    // Changing one's mind costs nothing.
    client.delete("/api/v1/encryption/seal").await.ok();
    let disable = keys.disable(&header, None).expect("disable");
    let disable = serde_json::to_value(&disable).expect("json");
    let refused = client
        .post("/api/auth/vault/disable", disable.clone())
        .await;
    refused.refused(unprocessable, "ENCRYPTION_IN_USE");
    client
        .post("/api/v1/encryption/disable", disable)
        .await
        .ok();
    assert_eq!(client.get("/api/v1/encryption").await.ok(), off);
    assert_eq!(owner.everything().await, before);

    let (keys, header) = create_vault(client).await;
    client.post("/api/v1/encryption/seal", json!({})).await.ok();
    let refused = client.post("/api/v1/encryption/seal/finish", json!({}));
    refused.await.refused(unprocessable, "RECORDS_MISSING");

    let rows = "SELECT id, kind FROM (
          SELECT user_id, id, 1 AS kind FROM accounts
          UNION ALL SELECT user_id, id, 2 FROM categories
          UNION ALL SELECT user_id, id, 5 FROM transactions
          UNION ALL SELECT user_id, id, 9 FROM mail_sources
        ) AS records WHERE user_id = (SELECT user_id FROM accounts WHERE id = $1)";
    let rows: Vec<(uuid::Uuid, i32)> = sqlx::query_as(rows)
        .bind(owner.bank.parse::<uuid::Uuid>().expect("id"))
        .fetch_all(&server.database.pool)
        .await
        .expect("rows");
    let changes = rows.iter().map(|(id, kind)| {
        let kind = i16::try_from(*kind).expect("small");
        sealed(&keys, 0, kind, &id.to_string())
    });
    let changes: Vec<Value> = changes.collect();
    let written = client.post(RECORDS, json!({ "changes": changes })).await;
    let written = written.ok();
    let versions: Vec<i64> = written["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|version| version.as_i64().expect("accepted"))
        .collect();
    let finish = client.post("/api/v1/encryption/seal/finish", json!({}));
    finish.await.ok();
    assert_eq!(count(&server, "transactions").await, 1);
    assert_eq!(count(&server, "mail_sources").await, 0);
    assert_eq!(other.transactions(&other.bank).await, 1);

    // Another device was faster.
    let position = rows.iter().position(|(id, _)| id.to_string() == source);
    let known = versions[position.expect("the source")];
    let last = *versions.iter().max().expect("a version");
    let change = |base| json!({ "changes": [sealed(&keys, base, 9, &source)] });
    let written = client.post(RECORDS, change(known)).await.ok();
    assert_eq!(written["versions"], json!([last + 1]));
    let written = client.post(RECORDS, change(known)).await.ok();
    assert_eq!(written["versions"], json!([null]));
    let page = client.get(&format!("{RECORDS}?after={last}")).await.ok();
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["id"], json!(source));

    let stranger = vault::Keys::generate(&mut vault::OsRandom);
    let foreign = json!({ "changes": [sealed(&stranger, 0, 5, &payment)] });
    let refused = client.post(RECORDS, foreign.clone()).await;
    refused.refused(unprocessable, "ENCRYPTION_KEY_REPLACED");
    let refused = other.client.post(RECORDS, foreign).await;
    refused.refused(unprocessable, "ENCRYPTION_OFF");
    let page = other.client.get(&format!("{RECORDS}?after=0")).await.ok();
    assert_eq!(page["total"], 0);

    // The key stays while records need it.
    let disable = keys.disable(&header, None).expect("disable");
    let disable = serde_json::to_value(&disable).expect("json");
    let refused = client.post("/api/v1/encryption/disable", disable.clone());
    refused.await.refused(unprocessable, "ENCRYPTION_PHASE");

    let open = async |version: i64, password: &str| {
        let sources = json!({ "sources": started["sources"] });
        let head = format!(
            "--edge\r\nContent-Disposition: form-data; name=\"version\"\r\n\r\n{version}\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\n{password}\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"sources\"\r\n\r\n{sources}\r\n"
        );
        let file = file_field("backup.zip");
        let parts = [
            head.as_bytes(),
            file.as_bytes(),
            &backup,
            b"\r\n--edge--\r\n",
        ];
        let form = parts.concat();
        let uri = "/api/v1/encryption/open";
        when_free(async || {
            let body = Body::from(form.clone());
            client.call("POST", uri, FORM, body).await
        })
        .await
    };
    let status = client.get("/api/v1/encryption").await.ok();
    let version = status["version"].as_i64().expect("version");
    let refused = open(version - 1, BACKUP_PASSWORD).await;
    refused.refused(unprocessable, "ENCRYPTION_PHASE");
    let refused = open(version, "another password").await;
    assert_eq!(refused.body["field"], "password");
    let status = client.get("/api/v1/encryption").await.ok();
    assert_eq!(status["phase"], "sealed");
    open(version, BACKUP_PASSWORD).await.ok();
    assert_eq!(count(&server, "sealed_records").await, 0);
    client
        .post("/api/v1/encryption/disable", disable)
        .await
        .ok();
    assert_eq!(client.get("/api/v1/encryption").await.ok(), off);
    assert_eq!(owner.everything().await, before);
    let sources = client.get("/api/v1/sources").await.ok();
    assert_eq!(sources["items"][0]["label"], "Mail");
    server.database.drop().await;
}
