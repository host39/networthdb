use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use axum::Extension;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use jiff::civil::date;
use networthdb_core::domains::accounts::entities::{
    AccountDraft, AccountSecrets, AccountType, MailRules,
};
use networthdb_core::domains::mail::entities::{SettingsDraft, SourceDraft, SourceSettings};
use networthdb_core::domains::mail::matching::MailQuery;
use networthdb_core::ports::mail_reader::{MailReader, Mailbox, Message};
use networthdb_core::ports::statement_reader::NamedFile;
use networthdb_core::{Clock, DomainError, DomainResult, SystemClock};
use networthdb_database::testing::TestDatabase;
use networthdb_middleware::Caller;
use networthdb_routes::{Books, Services};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

use crate::helpers::testing::{Server, config, send};
use crate::routes::tests::{Owner, id};

#[test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
fn health_answers_while_rules_are_running() {
    // One async thread and a held blocking worker let the test observe a real rule
    // request in flight without depending on the dataset or CPU speed to slow it down.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let server = Server::start().await;
        let owner = Owner::new(&server, "owner").await;
        let group = owner
            .client
            .post("/api/v1/rule-groups", json!({ "title": "Expenses" }))
            .await
            .ok();
        for (description, category) in [("Groceries", "Food"), ("Books", "Reading")] {
            let category = owner.category(category, None).await;
            owner
                .client
                .post(
                    "/api/v1/rules",
                    json!({
                        "groupId": group["id"],
                        "title": description,
                        "runOnCreate": false,
                        "when": { "type": "description_contains", "value": description },
                        "actions": [{ "type": "set_category", "categoryId": category }],
                    }),
                )
                .await
                .ok();
            for amount in 1..=6 {
                let mut payment = owner.payment("2024-06-01", amount * 100, &owner.expense);
                payment["description"] = json!(description);
                assert_eq!(owner.add(payment).await["category"], Value::Null);
            }
        }

        let (entered, ready) = oneshot::channel();
        let (release, held) = oneshot::channel();
        let worker = tokio::task::spawn_blocking(move || {
            entered.send(()).expect("test is listening");
            // If an assertion fails, dropping the sender also lets the worker go.
            let _ = held.blocking_recv();
        });
        ready.await.expect("blocking worker occupied");

        let path = format!("/api/v1/rule-groups/{}/apply", id(&group));
        let client = owner.client.clone();
        let uri = path.clone();
        let mut rules = tokio::spawn(async move { client.post(&uri, json!({})).await });
        assert!(
            timeout(Duration::from_millis(250), &mut rules)
                .await
                .is_err(),
            "rules should wait for the blocking worker"
        );
        let other = timeout(Duration::from_secs(2), owner.client.post(&path, json!({})))
            .await
            .expect("concurrent request finishes");
        other.refused(StatusCode::UNPROCESSABLE_ENTITY, "RULES_BUSY");
        let health = timeout(Duration::from_secs(1), owner.client.get("/health"))
            .await
            .expect("health answers while rule work is in flight");
        assert_eq!(health.status, StatusCode::OK);

        release.send(()).expect("unblock rule evaluation");
        worker.await.expect("blocking worker released");
        let report = rules.await.expect("rules finish").ok();
        assert_eq!(report["matched"], 12);
        assert_eq!(report["mutated"], 12);
        server.database.drop().await;
    });
}

const MAIL_LIMIT: &str = "The mail server sent more data than this job can read.";

#[derive(Default)]
struct FixtureReader(AtomicBool);

struct FixtureMailbox(Option<DomainResult<Message>>);

#[async_trait]
impl MailReader for FixtureReader {
    async fn check(&self, _: &SourceSettings) -> DomainResult<()> {
        Ok(())
    }

    async fn search(&self, _: &SourceSettings, _: &MailQuery) -> DomainResult<Box<dyn Mailbox>> {
        // The adapter's own tests exercise its bounded read. Here the two results let
        // the HTTP and job layers exercise refusal and recovery without a mail server.
        let result = if self.0.swap(true, Ordering::Relaxed) {
            let today = Some(SystemClock.today());
            Ok(Message {
                subject: "Bank statement".to_owned(),
                from: "statements@bank.example".to_owned(),
                sent: today,
                received: today,
                body: String::new(),
                files: vec![NamedFile {
                    name: "statement.csv".to_owned(),
                    content: include_bytes!(
                        "../../../../packages/statements/tests/fixtures/tables/accounts/kotak.csv"
                    )
                    .to_vec(),
                }],
            })
        } else {
            Err(DomainError::business_rule(MAIL_LIMIT, "MAIL_SERVER_FAILED"))
        };
        Ok(Box::new(FixtureMailbox(Some(result))))
    }
}

#[async_trait]
impl Mailbox for FixtureMailbox {
    fn len(&self) -> usize {
        usize::from(self.0.is_some())
    }

    async fn next(&mut self) -> DomainResult<Option<Message>> {
        self.0.take().transpose()
    }
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn mail_read_limit_appears_in_the_job_report() {
    let database = TestDatabase::migrated().await;
    let user = database.user("owner").await;
    let services = Services::new(
        crate::repositories(&database.pool, Arc::new(config().secrets)),
        Arc::new(networthdb_cards::load().expect("cards")),
        Arc::new(FixtureReader::default()),
    );
    let account = services
        .accounts
        .create(
            user,
            AccountDraft {
                account_type: AccountType::Bank,
                bank: "Kotak".to_owned(),
                variant: None,
                opening_date: date(2020, 1, 1),
                closing_date: None,
                secrets: AccountSecrets {
                    account_number: "1111111111".to_owned(),
                    mail: Some(MailRules {
                        subjects: vec!["Bank statement".to_owned()],
                        from_addresses: vec!["bank.example".to_owned()],
                        ..MailRules::default()
                    }),
                    ..AccountSecrets::default()
                },
            },
        )
        .await
        .expect("account");
    services
        .sources
        .create(
            user,
            SourceDraft {
                label: "Mailbox".to_owned(),
                settings: SettingsDraft::Thunderbird {
                    profile: "sample".to_owned(),
                },
            },
        )
        .await
        .expect("source");

    let books = Books::new(services);
    let runner = tokio::spawn(books.jobs.clone().run());
    let (api, _) = networthdb_routes::shared().split_for_parts();
    let api = api.layer(Extension(Caller(user))).with_state(books);
    let call = async |method: &str, path: &str| {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .expect("request");
        send(api.clone(), request).await
    };
    let sync = async || {
        let path = format!("/accounts/{}/statements/sync", account.id);
        let started = call("POST", &path).await;
        assert_eq!(started.status, StatusCode::ACCEPTED);
        let path = format!("/jobs/{}", id(&started.ok()));
        timeout(Duration::from_secs(5), async {
            loop {
                let job = call("GET", &path).await.ok();
                if job["finishedAt"] != Value::Null {
                    break job;
                }
                sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("job finished")
    };
    let refused = sync().await;
    assert_eq!(refused["status"], "failed");
    assert_eq!(refused["error"], MAIL_LIMIT);
    assert_eq!(
        refused["report"]["warnings"],
        json!([format!("Mailbox: {MAIL_LIMIT}")])
    );

    let next = sync().await;
    assert_eq!(next["status"], "completed", "{next}");
    assert_eq!(next["report"]["pending"], 1);
    runner.abort();
    database.drop().await;
}
