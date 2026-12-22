//! Imports made-up books from a database with the schema of the Node version.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::domains::ledger::repositories::LedgerRepository;
use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::domains::statements::repositories::StatementRepository;
use networthdb_core::{SecretBox, UserId};
use networthdb_database::DbPool;
use networthdb_database::repositories::{
    SqlxAccountRepository, SqlxLedgerRepository, SqlxStatementRepository,
};
use networthdb_database::testing::TestDatabase;
use networthdb_import::{Counts, Destination, OldKey, SourceConfig, UserReport, run};
use networthdb_security::AesSecretBox;
use rsauth::{AuthConfig, RsAuth};
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, Row};
use uuid::Uuid;

const MASTER: [u8; 32] = [7; 32];
const DATA_KEY: [u8; 32] = [8; 32];

const ALICE: Uuid = Uuid::from_u128(0xa1);
const BOB: Uuid = Uuid::from_u128(0xb0);
const SAVINGS: Uuid = Uuid::from_u128(1);
const CARD: Uuid = Uuid::from_u128(2);
const IMPORT: Uuid = Uuid::from_u128(0x50);
/// What a browser stores for a field that only it can read.
const SEALED_BY_BROWSER: &str = "AAAAAAAAAAAAAAAA.AAAAAAAAAAAAAAAAAAAAAAAA";

struct Setup {
    source: TestDatabase,
    target: TestDatabase,
    filestore: PathBuf,
    destination: Destination,
}

impl Setup {
    async fn new() -> Self {
        let source = TestDatabase::empty().await;
        for statement in include_str!("fixtures/node-schema.sql").split("--> statement-breakpoint")
        {
            execute(&source.pool, statement).await;
        }
        fill(&source.pool).await;
        let filestore = std::env::temp_dir().join(format!("networthdb-import-{}", Uuid::now_v7()));
        write_files(&filestore);

        let target = TestDatabase::migrated().await;
        let setup = rsauth::opaque::generate_setup();
        let auth = AuthConfig::parse(
            &[
                ("AUTH_OPAQUE_SETUP", setup.as_str()),
                (
                    "AUTH_ENCRYPTION_KEY",
                    "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                ),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into(),
        )
        .expect("valid auth config");
        let destination = Destination {
            pool: target.pool.clone(),
            auth: RsAuth::builder()
                .pool(target.pool.clone())
                .config(auth)
                .build()
                .await
                .expect("rsauth starts"),
            secrets: secrets(),
            replace: false,
        };
        Self {
            source,
            target,
            filestore,
            destination,
        }
    }

    fn config(&self) -> SourceConfig {
        let config = &self.source.config;
        SourceConfig {
            database: PgConnectOptions::new()
                .host(&config.host)
                .port(config.port)
                .database(&config.database)
                .username(&config.username)
                .password(&config.password),
            filestore: Some(self.filestore.clone()),
            key: Some(OldKey::parse(&"07".repeat(32)).expect("valid key")),
        }
    }

    async fn import(&self) -> Vec<UserReport> {
        run(self.config(), &self.destination).await.expect("runs")
    }

    async fn owner(&self, username: &str) -> UserId {
        let id = sqlx::query_scalar("SELECT id FROM auth.users WHERE username = $1")
            .bind(username)
            .fetch_one(&self.target.pool)
            .await
            .expect("imported");
        UserId::new(id)
    }

    async fn finish(self) {
        std::fs::remove_dir_all(&self.filestore).expect("removed");
        self.source.drop().await;
        self.target.drop().await;
    }
}

fn secrets() -> Arc<dyn SecretBox> {
    let key = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    Arc::new(AesSecretBox::parse(key).expect("valid key"))
}

fn seal(key: &[u8; 32], plaintext: &[u8]) -> Vec<u8> {
    let nonce = [3; 12];
    let cipher = Aes256Gcm::new_from_slice(key).expect("valid key");
    let sealed = cipher.encrypt(&Nonce::from(nonce), plaintext);
    let encode = |bytes: &[u8]| URL_SAFE_NO_PAD.encode(bytes);
    let sealed = encode(&sealed.expect("seals"));
    format!("NWENC1\n{}.{sealed}", encode(&nonce)).into_bytes()
}

async fn execute(pool: &DbPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .expect("statement runs");
}

async fn fill(pool: &DbPool) {
    execute(pool, include_str!("fixtures/books.sql")).await;
    sqlx::query("UPDATE users SET encryption_secret = $1 WHERE id = $2")
        .bind(seal(&MASTER, &DATA_KEY))
        .bind(ALICE)
        .execute(pool)
        .await
        .expect("key stored");
    let secrets = br#"{"passwords":["made-up"],"mail":{"subjects":["Statement"],"bodyContains":[],
        "fromAddresses":["bank@example.com"]},"statement":null}"#;
    sqlx::query("UPDATE accounts SET secrets = $1 WHERE id = $2")
        .bind(seal(&DATA_KEY, secrets))
        .bind(SAVINGS)
        .execute(pool)
        .await
        .expect("secrets stored");
}

fn write_files(filestore: &Path) {
    let vault = filestore.join(ALICE.to_string()).join(".vault");
    let metadata = format!(
        r#"{{"account_id":"{SAVINGS}","statements":[
          {{"statement_date":"2024-07","formats":["pdf","transactions"],"opening_balance":"0.00",
            "closing_balance":"1,150.50","period_start":"01-06-2024","period_end":"30-06-2024",
            "period_approximate":false,"granularity":"monthly","covered_months":["2024-06"],
            "year_key":null,"transactions_synced":true,"transactions_import_id":"{IMPORT}"}},
          {{"statement_date":"FY23-2024","formats":["csv"],"opening_balance":null,
            "closing_balance":null,"period_start":null,"period_end":null,
            "period_approximate":true,"granularity":"annual","covered_months":[],
            "year_key":"FY23-2024","transactions_synced":false,"transactions_import_id":null}},
          {{"statement_date":"unknown-month","formats":[],"opening_balance":null,
            "closing_balance":null,"period_start":null,"period_end":null,
            "period_approximate":true,"granularity":"monthly","covered_months":[],
            "year_key":null,"transactions_synced":false,"transactions_import_id":null}}]}}"#
    );
    for (file, content) in [
        (format!("bank/{SAVINGS}/metadata.json"), metadata.as_str()),
        (format!("FY24-2025/bank/{SAVINGS}/2024-07.pdf"), "a pdf"),
        (
            format!("FY24-2025/bank/{SAVINGS}/transactions-2024-07.csv"),
            "transactions",
        ),
        (format!("FY23-2024/bank/{SAVINGS}/2024.csv"), "a csv"),
        (format!("FY24-2025/bank/{SAVINGS}/2025-01.txt"), "stray"),
    ] {
        let path = vault.join(format!("{file}.nwenc"));
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("created");
        std::fs::write(path, seal(&DATA_KEY, content.as_bytes())).expect("written");
    }
}

/// Every row of `tables` as text.
async fn dump(pool: &DbPool, tables: &[&str]) -> Vec<String> {
    let mut rows = Vec::new();
    for table in tables {
        let sql = format!("SELECT '{table} ' || t::text AS row FROM {table} t ORDER BY 1");
        let found = sqlx::query(AssertSqlSafe(sql)).fetch_all(pool).await;
        rows.extend(found.expect("read").iter().map(|row| row.get(0)));
    }
    rows
}

/// Without the tables that hold sealed values, which differ each time, and new ids.
const TARGET_TABLES: [&str; 9] = [
    "auth.users",
    "categories",
    "tags",
    "transaction_imports",
    "transactions",
    "transaction_tags",
    "rule_groups",
    "rules",
    "auth.opaque_enrollments",
];

const SOURCE_TABLES: [&str; 11] = [
    "users",
    "accounts",
    "transaction_categories",
    "transaction_tags",
    "transaction_tag_assignments",
    "transaction_imports",
    "transactions",
    "transactions_monthly_summary",
    "transaction_rule_groups",
    "transaction_rules",
    "users_vault",
];

#[tokio::test]
#[ignore = "needs Postgres"]
async fn imports_the_books_and_repeats_it() {
    let mut setup = Setup::new().await;
    let before = dump(&setup.source.pool, &SOURCE_TABLES).await;

    let reports = setup.import().await;
    let [alice, bob] = reports.as_slice() else {
        panic!("two users");
    };
    assert_eq!(alice.differences, Vec::<String>::new());
    assert_eq!(bob.differences, Vec::<String>::new());
    assert_eq!(
        alice.counts,
        Counts {
            accounts: 5,
            categories: 2,
            tags: 2,
            transactions: 4,
            rules: 1,
            statements: 2,
            files: 3,
        }
    );
    assert!(alice.enrollment.is_some() && bob.enrollment.is_some());
    for part in [
        "number is sealed",
        "display name",
        "rule",
        "unknown-month",
        "2025-01.txt",
    ] {
        let found = alice.notes.iter().filter(|note| note.contains(part));
        assert_eq!(found.count(), 1, "{part}: {:?}", alice.notes);
    }
    assert_eq!(alice.notes.len(), 5);
    check_alice(&setup).await;

    let imported = dump(&setup.target.pool, &TARGET_TABLES).await;
    let refused = run(setup.config(), &setup.destination).await;
    let refused = refused.err().expect("data is there").to_string();
    assert!(refused.contains("--replace"), "{refused}");

    setup.destination.replace = true;
    let again = setup.import().await;
    assert!(again.iter().all(|report| report.differences.is_empty()));
    assert!(again.iter().all(|report| report.enrollment.is_none()));
    assert_eq!(again[0].counts, alice.counts);
    check_alice(&setup).await;
    assert_eq!(dump(&setup.target.pool, &TARGET_TABLES).await, imported);

    assert_eq!(dump(&setup.source.pool, &SOURCE_TABLES).await, before);
    setup.finish().await;
}

async fn check_alice(setup: &Setup) {
    let pool = &setup.target.pool;
    let owner = setup.owner("alice").await;
    let accounts = SqlxAccountRepository::new(pool.clone(), secrets());
    let account = |id| {
        let accounts = &accounts;
        async move {
            let account = accounts.get(owner, id).await.expect("read");
            account.expect("imported")
        }
    };
    let savings = account(SAVINGS).await;
    assert_eq!(savings.secrets.account_number, "000111222333");
    assert_eq!(savings.secrets.passwords, ["made-up"]);
    let mail = savings.secrets.mail.expect("mail rules");
    assert_eq!(mail.from_addresses, ["bank@example.com"]);
    assert_eq!(account(CARD).await.secrets.account_number, "");

    let ledger = SqlxLedgerRepository::new(pool.clone());
    let balances = |on: &str| ledger.balances(owner, on.parse().expect("date"));
    let june = balances("2024-06-30").await.expect("read");
    assert_eq!((june[&SAVINGS], june[&CARD]), (115_050, -2_000));
    let july = balances("2024-07-31").await.expect("read");
    assert_eq!((july[&SAVINGS], july[&CARD]), (113_050, 0));

    let statements = SqlxStatementRepository::new(pool.clone(), secrets());
    let list = statements.list(owner, SAVINGS).await.expect("read");
    let [annual, month] = list.as_slice() else {
        panic!("two statements");
    };
    assert_eq!(annual.period.to_string(), "FY23-2024");
    assert_eq!(annual.range.to.to_string(), "2024-03-31");
    assert!(!annual.approximate && !annual.transactions_synced);
    assert_eq!(month.period.to_string(), "2024-06");
    assert!(!month.approximate && month.transactions_synced);
    assert_eq!(month.import_id, Some(IMPORT));
    assert_eq!(
        (month.opening_balance, month.closing_balance),
        (Some(0), Some(115_050))
    );
    let pdf = statements.file(owner, month.id, FileFormat::Pdf).await;
    assert_eq!(pdf.expect("read").as_deref(), Some(b"a pdf".as_slice()));
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn reports_a_monthly_summary_that_does_not_add_up() {
    let setup = Setup::new().await;
    execute(
        &setup.source.pool,
        "UPDATE transactions_monthly_summary SET amount_closing = amount_closing + 1
         WHERE account_id = '00000000-0000-0000-0000-000000000001' AND month = 6",
    )
    .await;
    let reports = setup.import().await;
    assert_eq!(reports[0].differences.len(), 1);
    assert!(reports[0].differences[0].contains("on 2024-06-30"));
    setup.finish().await;
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn needs_the_key_of_an_encrypted_source() {
    let setup = Setup::new().await;
    for key in [None, Some(OldKey::parse(&"09".repeat(32)).expect("key"))] {
        let config = SourceConfig {
            key,
            ..setup.config()
        };
        let error = run(config, &setup.destination).await.err();
        assert!(
            error
                .expect("refused")
                .to_string()
                .contains("SOURCE_SECRET")
        );
    }
    setup.finish().await;
}

/// An enrollment token is shown once, so it must come out even when the import stops.
#[tokio::test]
#[ignore = "needs Postgres"]
async fn reports_the_token_of_a_user_whose_import_stops() {
    let setup = Setup::new().await;
    let metadata = format!("{ALICE}/.vault/bank/{SAVINGS}/metadata.json.nwenc");
    std::fs::write(setup.filestore.join(metadata), seal(&DATA_KEY, b"not json")).expect("written");
    let reports = setup.import().await;
    assert!(reports[0].enrollment.is_some());
    assert!(reports[0].differences[0].contains("stopped"));
    assert!(reports[1].differences.is_empty());
    setup.finish().await;
}

#[test]
fn fixture_ids_match() {
    let books = include_str!("fixtures/books.sql");
    for id in [ALICE, BOB, SAVINGS, CARD, IMPORT] {
        assert!(books.contains(&id.to_string()));
    }
    assert!(books.contains(SEALED_BY_BROWSER));
}
