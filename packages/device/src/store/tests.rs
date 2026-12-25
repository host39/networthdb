use std::collections::VecDeque;

use async_trait::async_trait;
use jiff::civil::{Date, date};
use networthdb_core::domains::accounts::entities::{
    Account, AccountDraft, AccountSecrets, AccountType, MailRules,
};
use networthdb_core::domains::dashboard::Bucket;
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::ledger::repositories::{
    AccountTotals, LedgerChange, TransactionFilter,
};
use networthdb_core::domains::mail::entities::{
    JobStatus, SettingsDraft, SourceDraft, SourceSettings, SyncJob,
};
use networthdb_core::domains::mail::matching::MailQuery;
use networthdb_core::domains::statements::entities::{FileFormat, Statement};
use networthdb_core::domains::statements::repositories::{NewStatementFile, StatementChange};
use networthdb_core::domains::statements::services::StatementUpload;
use networthdb_core::domains::taxonomy::entities::{Category, Tag};
use networthdb_core::ports::mail_reader::{MailReader, Mailbox, Message};
use networthdb_core::ports::statement_reader::NamedFile;
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{Clock, PaginationOptions, SystemClock, UserId};
use networthdb_mail::MailSources;
use networthdb_routes::{Repositories, Services};
use tempfile::TempDir;
use uuid::Uuid;

use super::*;

pub const OWNER: UserId = UserId::new(Uuid::from_u128(1));
const KEY: StoreKey = [7; 32];

pub struct Books {
    folder: TempDir,
    pub store: Store,
    pub repositories: Repositories,
}

impl Books {
    pub fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let store = Store::open(&folder.path().join("books.db"), &KEY, OWNER).expect("opens");
        Self {
            repositories: store.repositories(),
            store,
            folder,
        }
    }
}

pub fn account(user: UserId, bank: &str) -> Account {
    let draft = AccountDraft {
        account_type: AccountType::Bank,
        bank: bank.to_owned(),
        variant: None,
        opening_date: date(2020, 1, 1),
        closing_date: None,
        secrets: AccountSecrets {
            account_number: "1234567890".to_owned(),
            passwords: vec!["statement password".to_owned()],
            ..AccountSecrets::default()
        },
    };
    Account::new(user, draft, SystemClock.now()).expect("account")
}

pub fn transaction(source: &Account, target: &Account, on: Date, amount: i64) -> Transaction {
    let input = TransactionInput {
        date: on,
        amount,
        source_account_id: source.id,
        destination_account_id: target.id,
        description: format!("Payment 100% of {amount}"),
        ref_no: None,
        category_id: None,
        subcategory_id: None,
        tag_ids: Vec::new(),
    };
    Transaction::new(source.user_id, input, None, SystemClock.now()).expect("transaction")
}

pub fn statement(account: &Account, period: &str) -> Statement {
    let period = period.parse().expect("period");
    Statement::new(account.user_id, account.id, period, SystemClock.now())
}

fn code(error: &DomainError) -> &str {
    error.code()
}

#[tokio::test]
async fn installing_mail_review_preserves_existing_local_records() {
    let folder = TempDir::new().expect("folder");
    let path = folder.path().join("books.db");
    let bank = account(OWNER, "Bank");
    {
        let version_one = Store::open(&path, &KEY, OWNER).expect("opened");
        version_one
            .repositories()
            .accounts
            .insert(&bank)
            .await
            .expect("local account");
        version_one
            .write_quietly("store.test.previous-version", |connection| {
                connection.execute_batch("DROP TABLE statement_mail; PRAGMA user_version = 1;")?;
                Ok(())
            })
            .await
            .expect("simulated previous version");
    }
    let upgraded =
        Store::open(&path, &KEY, OWNER).expect("upgraded without replacing the database");
    let repositories = upgraded.repositories();
    assert_eq!(
        repositories
            .accounts
            .get(OWNER, bank.id)
            .await
            .expect("read"),
        Some(bank.clone())
    );
    assert!(
        repositories
            .statements
            .pending_mail(OWNER, bank.id)
            .await
            .expect("queue")
            .is_empty()
    );
}

#[tokio::test]
async fn statement_changes_roll_back_with_their_files_and_rows() {
    let books = Books::new();
    let (bank, other) = (account(OWNER, "Bank"), account(OWNER, "Other"));
    let repositories = &books.repositories;
    for account in [&bank, &other] {
        repositories
            .accounts
            .insert(account)
            .await
            .expect("inserted");
    }
    let statement = statement(&bank, "2024-06");
    let import = TransactionImport::new(OWNER, bank.id, SystemClock.now());
    let mut row = transaction(&bank, &other, date(2024, 6, 2), 100);
    row.import_id = Some(import.id);
    let plan = || StatementChange {
        before: Vec::new(),
        files: vec![NewStatementFile {
            statement: statement.clone(),
            format: FileFormat::Csv,
            content: b"first file".to_vec(),
        }],
        ledger: vec![LedgerChange {
            insert: vec![row.clone()],
            add_import: Some(import.clone()),
            synced_statement: Some(statement.id),
            ..LedgerChange::default()
        }],
        ..StatementChange::default()
    };
    let mut invalid = plan();
    invalid.ledger.push(LedgerChange {
        synced_statement: Some(Uuid::new_v4()),
        ..LedgerChange::default()
    });
    let statements = &repositories.statements;
    assert!(statements.apply(&bank, invalid).await.is_err());
    assert!(
        statements
            .list(OWNER, bank.id)
            .await
            .expect("list")
            .is_empty()
    );
    assert!(
        statements
            .file(OWNER, statement.id, FileFormat::Csv)
            .await
            .expect("file")
            .is_none()
    );
    assert!(
        repositories
            .ledger
            .find(OWNER, &[row.id])
            .await
            .expect("rows")
            .is_empty()
    );
    assert!(
        repositories
            .ledger
            .find_import(OWNER, import.id)
            .await
            .expect("import")
            .is_none()
    );
    statements.apply(&bank, plan()).await.expect("retry");
    assert_eq!(
        repositories
            .ledger
            .find(OWNER, &[row.id])
            .await
            .expect("rows"),
        [row]
    );
    assert!(statements.list(OWNER, bank.id).await.expect("list")[0].transactions_synced);
}

#[tokio::test]
async fn annual_upload_leaves_an_unreadable_month_untouched() {
    let books = Books::new();
    let bank = account(OWNER, "HDFC");
    let repositories = &books.repositories;
    repositories.accounts.insert(&bank).await.expect("account");
    let june = statement(&bank, "2024-06");
    repositories
        .statements
        .add_file(&june, FileFormat::Pdf, b"unreadable statement")
        .await
        .expect("existing file");
    repositories
        .ledger
        .apply(
            OWNER,
            LedgerChange {
                synced_statement: Some(june.id),
                ..LedgerChange::default()
            },
        )
        .await
        .expect("marked as previously imported");
    let before = repositories
        .statements
        .list(OWNER, bank.id)
        .await
        .expect("list");

    let services = Services::new(
        books.store.repositories(),
        Arc::new(networthdb_cards::load().expect("cards")),
        Arc::new(MailSources::new(None)),
    );
    let annual = StatementUpload {
        file_name: "2024.csv".to_owned(),
        content: b"Date,Description,Ref,Credited,Debited\n2024-06-02,Coffee,,0,1.00".to_vec(),
        period: Some("2024".to_owned()),
        opening_balance: None,
        closing_balance: None,
        replace_empty_months: Vec::new(),
    };
    let error = services
        .statements
        .upload(OWNER, bank.id, annual)
        .await
        .expect_err("unreadable month");
    assert_eq!(error.public_message(), "This file could not be read.");
    assert_eq!(
        repositories
            .statements
            .list(OWNER, bank.id)
            .await
            .expect("list"),
        before
    );
    assert_eq!(
        repositories
            .ledger
            .list(OWNER, &TransactionFilter::default(), None)
            .await
            .expect("ledger")
            .total,
        0
    );
}

#[tokio::test]
async fn a_partial_year_only_replaces_rows_within_its_dates() {
    let books = Books::new();
    let bank = account(OWNER, "HDFC");
    books
        .repositories
        .accounts
        .insert(&bank)
        .await
        .expect("account");
    let services = Services::new(
        books.store.repositories(),
        Arc::new(networthdb_cards::load().expect("cards")),
        Arc::new(MailSources::new(None)),
    );
    let upload = async |period, rows| {
        services
            .statements
            .upload(OWNER, bank.id, csv_statement(period, rows))
            .await
            .expect("uploaded")
    };
    upload("2024-01", "2024-01-03,January,,1,0").await;
    upload("2024-02", "2024-02-02,February original,,1,0").await;
    upload("2024-11", "2024-11-03,November,,1,0").await;
    let year = upload("2024", "2024-02-02,February annual,,1,0").await;
    upload("2024-12", "2024-12-03,December,,1,0").await;
    let day = date(2024, 2, 2);
    assert_eq!(year[0].statement.range, DateRange { from: day, to: day });
    assert_eq!(
        descriptions(&books).await,
        ["December", "November", "February annual", "January"]
    );

    services
        .statements
        .delete(OWNER, bank.id, year[0].statement.id)
        .await
        .expect("removed");
    assert_eq!(
        descriptions(&books).await,
        ["December", "November", "February original", "January"]
    );
    assert!(
        books
            .repositories
            .statements
            .file(OWNER, year[0].statement.id, FileFormat::Csv)
            .await
            .expect("looked up")
            .is_none()
    );
}

#[tokio::test]
async fn a_year_requires_confirmation_for_missing_months_with_rows() {
    let books = Books::new();
    let bank = account(OWNER, "HDFC");
    books
        .repositories
        .accounts
        .insert(&bank)
        .await
        .expect("account");
    let services = Services::new(
        books.store.repositories(),
        Arc::new(networthdb_cards::load().expect("cards")),
        Arc::new(MailSources::new(None)),
    );
    let upload = async |input| services.statements.upload(OWNER, bank.id, input).await;
    let annual = csv_statement("2024", "2024-02-02,February,,1,0\n2024-04-04,April,,1,0");
    let year = upload(annual.clone()).await.expect("annual statement");
    upload(csv_statement("2024-03", "2024-03-03,March,,1,0"))
        .await
        .expect("March statement");
    assert_eq!(descriptions(&books).await, ["April", "March", "February"]);
    services
        .statements
        .delete(OWNER, bank.id, year[0].statement.id)
        .await
        .expect("removed");
    let error = upload(annual.clone())
        .await
        .expect_err("needs confirmation");
    assert_eq!(error.code(), "STATEMENT_EMPTY_MONTHS");
    assert_eq!(error.context()["months"], serde_json::json!(["2024-03"]));
    assert_eq!(descriptions(&books).await, ["March"]);

    let year = upload(StatementUpload {
        replace_empty_months: vec![date(2024, 3, 1)],
        ..annual
    })
    .await
    .expect("approved");
    assert_eq!(descriptions(&books).await, ["April", "February"]);
    services
        .statements
        .delete(OWNER, bank.id, year[0].statement.id)
        .await
        .expect("removed");
    assert_eq!(descriptions(&books).await, ["March"]);
}

struct TestMail(std::sync::Mutex<VecDeque<Message>>);

struct TestMailbox(VecDeque<Message>);

#[async_trait]
impl MailReader for TestMail {
    async fn check(&self, _: &SourceSettings) -> DomainResult<()> {
        Ok(())
    }

    async fn search(&self, _: &SourceSettings, _: &MailQuery) -> DomainResult<Box<dyn Mailbox>> {
        let messages = std::mem::take(&mut *self.0.lock().expect("mail queue"));
        Ok(Box::new(TestMailbox(messages)))
    }
}

#[async_trait]
impl Mailbox for TestMailbox {
    fn len(&self) -> usize {
        self.0.len()
    }

    async fn next(&mut self) -> DomainResult<Option<Message>> {
        Ok(self.0.pop_front())
    }
}

#[tokio::test]
async fn mail_only_changes_ledger_after_approval() {
    const BANK_CSV: &[u8] =
        include_bytes!("../../../statements/tests/fixtures/tables/accounts/kotak.csv");
    const APP_CSV: &[u8] = b"Date,Description,Ref,Credited,Debited\n2024-05-04,Coffee,,0,1.00";
    let books = Books::new();
    let mut bank = account(OWNER, "Kotak");
    bank.secrets.mail = Some(MailRules {
        subjects: vec!["Bank statement".to_owned()],
        from_addresses: vec!["bank.example".to_owned()],
        ..MailRules::default()
    });
    books
        .repositories
        .accounts
        .insert(&bank)
        .await
        .expect("account");
    let today = SystemClock.today();
    let mail = |sender: &str, name: &str, content: &[u8]| Message {
        subject: "Bank statement".to_owned(),
        from: sender.to_owned(),
        sent: Some(today),
        received: Some(today),
        body: String::new(),
        files: vec![NamedFile {
            name: name.to_owned(),
            content: content.to_vec(),
        }],
    };
    let unread = Arc::new(TestMail(std::sync::Mutex::new(VecDeque::from([
        mail("notices@unrelated.example", "account.csv", BANK_CSV),
        mail(
            "notices@unrelated.example",
            "account.xlsx",
            b"sample attachment",
        ),
        mail(
            "notices@unrelated.example",
            "account.pdf",
            b"sample attachment",
        ),
        mail("statement@bank.example", "export.csv", APP_CSV),
        mail("statement@bank.example", "account.csv", BANK_CSV),
        mail("statement@bank.example", "copy.csv", BANK_CSV),
    ]))));
    let services = Services::new(
        books.store.repositories(),
        Arc::new(networthdb_cards::load().expect("cards")),
        unread.clone(),
    );
    services
        .sources
        .create(
            OWNER,
            SourceDraft {
                label: "Test mail".to_owned(),
                settings: SettingsDraft::Thunderbird {
                    profile: "sample".to_owned(),
                },
            },
        )
        .await
        .expect("mail source");
    let sync = async || {
        let job = services
            .sync
            .start(OWNER, bank.id)
            .await
            .expect("scheduled");
        let claimed = services.sync.claim().await.expect("claim").expect("job");
        services.sync.run(claimed).await.expect("fetched");
        services
            .sync
            .job(OWNER, job.id)
            .await
            .expect("report")
            .report
    };
    let report = sync().await;
    assert_eq!(report.pending, 1);
    assert_eq!(report.known, 1);
    assert_eq!(report.other, 1);
    assert!(descriptions(&books).await.is_empty());
    let pending = services
        .statements
        .pending_mail(OWNER, bank.id)
        .await
        .expect("pending");
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].sender, "statement@bank.example");

    services
        .statements
        .discard_mail(OWNER, bank.id, pending[0].id)
        .await
        .expect("discarded");
    assert!(descriptions(&books).await.is_empty());
    unread.0.lock().expect("mail queue").push_back(mail(
        "statement@bank.example",
        "account.csv",
        BANK_CSV,
    ));
    assert_eq!(sync().await.pending, 1);

    let pending = services
        .statements
        .pending_mail(OWNER, bank.id)
        .await
        .expect("pending");
    let outcomes = services
        .statements
        .approve_mail(OWNER, bank.id, pending[0].id, &[])
        .await
        .expect("accepted");
    assert_eq!(outcomes[0].transactions, Some(2));
    assert_eq!(descriptions(&books).await.len(), 2);
    assert!(
        services
            .statements
            .pending_mail(OWNER, bank.id)
            .await
            .expect("pending")
            .is_empty()
    );
}

#[tokio::test]
async fn deleting_one_statement_file_restores_rows_from_the_remaining_file() {
    let books = Books::new();
    let mut card = account(OWNER, "OneCard");
    card.account_type = AccountType::CreditCard;
    card.secrets.passwords = vec!["example".to_owned()];
    books
        .repositories
        .accounts
        .insert(&card)
        .await
        .expect("account");
    let services = Services::new(
        books.store.repositories(),
        Arc::new(networthdb_cards::load().expect("cards")),
        Arc::new(MailSources::new(None)),
    );
    let upload = async |input| services.statements.upload(OWNER, card.id, input).await;
    let base = upload(csv_statement("2021-08", "2021-08-03,Original CSV,,1,0"))
        .await
        .expect("CSV");
    let format = FileFormat::Pdf;
    let content = include_bytes!("../../../statements/tests/fixtures/files/onecard.pdf");
    let pdf = StatementUpload {
        file_name: "2021-08.pdf".to_owned(),
        content: content.to_vec(),
        period: Some("2021-08".to_owned()),
        opening_balance: None,
        closing_balance: None,
        replace_empty_months: Vec::new(),
    };
    assert_eq!(
        upload(pdf.clone()).await.expect("PDF")[0].transactions,
        Some(5)
    );
    assert_eq!(descriptions(&books).await.len(), 5);
    let id = base[0].statement.id;
    services
        .statements
        .delete_file(OWNER, card.id, id, format, &[])
        .await
        .expect("deleted PDF");
    assert_eq!(descriptions(&books).await, ["Original CSV"]);
    assert!(
        services
            .statements
            .download(OWNER, card.id, id, FileFormat::Csv)
            .await
            .is_ok()
    );
    assert!(
        services
            .statements
            .download(OWNER, card.id, id, format)
            .await
            .is_err()
    );
    assert_eq!(upload(pdf).await.expect("new PDF")[0].transactions, Some(5));
}

fn csv_statement(period: &str, rows: &str) -> StatementUpload {
    StatementUpload {
        file_name: format!("{period}.csv"),
        content: format!("Date,Description,Ref,Credited,Debited\n{rows}").into_bytes(),
        period: Some(period.to_owned()),
        opening_balance: None,
        closing_balance: None,
        replace_empty_months: Vec::new(),
    }
}

async fn descriptions(books: &Books) -> Vec<String> {
    books
        .repositories
        .ledger
        .list(OWNER, &TransactionFilter::default(), None)
        .await
        .expect("ledger")
        .items
        .into_iter()
        .map(|row| row.values.description)
        .collect()
}

#[tokio::test]
async fn ledger_filters_pages_and_sums() {
    let books = Books::new();
    let accounts = &books.repositories.accounts;
    let ledger = &books.repositories.ledger;
    let taxonomy = &books.repositories.taxonomy;
    let user = OWNER;
    let (first, second) = (account(user, "HDFC"), account(user, "ICICI"));
    accounts.insert(&first).await.expect("inserted");
    accounts.insert(&second).await.expect("inserted");
    let now = SystemClock.now();
    let tag = Tag::new(user, "trip", now).expect("tag");
    taxonomy.insert_tag(&tag).await.expect("inserted");

    let mut items = vec![
        transaction(&first, &second, date(2024, 6, 1), 100),
        transaction(&second, &first, date(2024, 6, 2), 30),
        transaction(&first, &second, date(2024, 7, 1), 5),
    ];
    items[1].values.tag_ids = vec![tag.id];
    let change = LedgerChange {
        insert: items.clone(),
        ..LedgerChange::default()
    };
    ledger.apply(user, change).await.expect("inserted");

    let find = async |filter: TransactionFilter| {
        let found = ledger.list(user, &filter, None).await.expect("list");
        found
            .items
            .iter()
            .map(|item| item.values.amount)
            .collect::<Vec<_>>()
    };
    let june = DateRange {
        from: date(2024, 6, 1),
        to: date(2024, 6, 30),
    };
    let all = TransactionFilter::default;
    assert_eq!(find(all()).await, [5, 30, 100]);
    assert_eq!(
        find(TransactionFilter {
            range: Some(june),
            ..all()
        })
        .await,
        [30, 100]
    );
    assert_eq!(
        find(TransactionFilter {
            tag_id: Some(tag.id),
            ..all()
        })
        .await,
        [30]
    );
    assert_eq!(
        find(TransactionFilter {
            source_account_id: Some(first.id),
            ..all()
        })
        .await,
        [5, 100]
    );
    assert_eq!(
        find(TransactionFilter {
            amount_min: Some(10),
            amount_max: Some(50),
            ..all()
        })
        .await,
        [30]
    );
    for (word, count) in [("PAYMENT", 3), ("100% of 5", 1), ("%of", 0), ("_", 0)] {
        let filter = TransactionFilter {
            word: Some(word.to_owned()),
            ..all()
        };
        assert_eq!(find(filter).await.len(), count, "{word}");
    }

    let page = PaginationOptions {
        limit: 1,
        offset: 1,
    };
    let page = ledger.list(user, &all(), Some(page)).await.expect("page");
    assert_eq!((page.total, page.items), (3, vec![items[1].clone()]));

    let totals = ledger.totals(user, first.id, &all()).await.expect("totals");
    assert_eq!(
        totals,
        AccountTotals {
            credit: 30,
            debit: 105,
            count: 3
        }
    );
    let balances = ledger.balances(user, june.to).await.expect("balances");
    assert_eq!(balances[&first.id], -70);
    assert_eq!(balances[&second.id], 70);
    assert_eq!(
        ledger.first_date(user, Some(first.id)).await.expect("date"),
        Some(june.from)
    );
}

#[tokio::test]
async fn ledger_changes_apply_as_one() {
    let books = Books::new();
    let accounts = &books.repositories.accounts;
    let ledger = &books.repositories.ledger;
    let user = OWNER;
    let (first, second) = (account(user, "HDFC"), account(user, "ICICI"));
    accounts.insert(&first).await.expect("inserted");
    accounts.insert(&second).await.expect("inserted");
    let now = SystemClock.now();

    let import = TransactionImport::new(user, first.id, now);
    let mut item = transaction(&first, &second, date(2024, 6, 1), 100);
    item.import_id = Some(import.id);
    let change = LedgerChange {
        add_import: Some(import.clone()),
        insert: vec![item.clone()],
        ..LedgerChange::default()
    };
    ledger.apply(user, change).await.expect("imported");

    let gone = transaction(&first, &second, date(2024, 6, 2), 1);
    item.values.amount = 7;
    let change = LedgerChange {
        update: vec![
            (item.clone(), item.updated_at),
            (gone.clone(), gone.updated_at),
        ],
        ..LedgerChange::default()
    };
    let error = ledger.apply(user, change).await.expect_err("one is gone");
    assert_eq!(code(&error), "STALE");
    let kept = ledger.find(user, &[item.id]).await.expect("found");
    assert_eq!(kept[0].values.amount, 100, "nothing changed");

    let seen = kept[0].updated_at;
    let mut newer = kept[0].clone();
    newer.updated_at = Transaction::next_update(seen, SystemClock.now());
    newer.values.amount = 200;
    ledger
        .apply(
            user,
            LedgerChange {
                update: vec![(newer.clone(), seen)],
                ..LedgerChange::default()
            },
        )
        .await
        .expect("newer edit saved");
    for change in [
        LedgerChange {
            update: vec![(item.clone(), seen)],
            ..LedgerChange::default()
        },
        LedgerChange {
            delete: vec![(item.id, seen)],
            ..LedgerChange::default()
        },
    ] {
        let error = ledger.apply(user, change).await.expect_err("stale version");
        assert_eq!(code(&error), "STALE");
    }
    assert_eq!(ledger.find(user, &[item.id]).await.expect("found"), [newer]);

    let mut stray = transaction(&first, &second, date(2024, 6, 2), 1);
    stray.values.destination_account_id = Uuid::now_v7();
    let change = LedgerChange {
        insert: vec![stray],
        ..LedgerChange::default()
    };
    let error = ledger
        .apply(user, change)
        .await
        .expect_err("no such account");
    assert_eq!(code(&error), "STALE");

    let change = LedgerChange {
        remove_import: Some(import.id),
        ..LedgerChange::default()
    };
    ledger.apply(user, change).await.expect("removed");
    assert_eq!(ledger.find(user, &[item.id]).await.expect("found"), []);
    assert_eq!(
        ledger.find_import(user, import.id).await.expect("read"),
        None
    );
}

#[tokio::test]
async fn a_statement_enters_the_ledger_once_when_synced_twice_at_once() {
    let books = Books::new();
    let accounts = &books.repositories.accounts;
    let ledger = &books.repositories.ledger;
    let statements = &books.repositories.statements;
    let user = OWNER;
    let (bank, other) = (account(user, "HDFC"), account(user, "ICICI"));
    accounts.insert(&bank).await.expect("inserted");
    accounts.insert(&other).await.expect("inserted");
    let period = "2024-06".parse().expect("period");
    let statement = Statement::new(user, bank.id, period, SystemClock.now());
    statements
        .add_file(&statement, FileFormat::Csv, b"rows")
        .await
        .expect("stored");

    let sync = |previous: Option<Uuid>| {
        let import = TransactionImport::new(user, bank.id, SystemClock.now());
        let mut item = transaction(&bank, &other, date(2024, 6, 1), 100);
        item.import_id = Some(import.id);
        LedgerChange {
            remove_import: previous,
            add_import: Some(import),
            insert: vec![item],
            synced_statement: Some(statement.id),
            ..LedgerChange::default()
        }
    };
    let total = async || {
        let all = ledger.list(user, &TransactionFilter::default(), None).await;
        all.expect("list").total
    };
    let first = sync(None);
    let import = first.add_import.as_ref().map(|import| import.id);
    ledger.apply(user, first).await.expect("first");
    let error = ledger.apply(user, sync(None)).await.expect_err("too late");
    assert_eq!(code(&error), "STALE");

    let (left, right) = tokio::join!(
        ledger.apply(user, sync(import)),
        ledger.apply(user, sync(import))
    );
    assert_eq!(
        [&left, &right].iter().filter(|done| done.is_ok()).count(),
        1
    );
    assert_eq!(total().await, 1);
}

#[tokio::test]
async fn names_are_unique_and_deleted_categories_leave_the_ledger() {
    let books = Books::new();
    let accounts = &books.repositories.accounts;
    let ledger = &books.repositories.ledger;
    let taxonomy = &books.repositories.taxonomy;
    let user = OWNER;
    let now = SystemClock.now();
    let new = |parent, name| Category::new(user, parent, name, now).expect("category");
    let food = new(None, "Food");
    let groceries = new(Some(food.id), "Groceries");
    let categories = [food.clone(), groceries.clone()];
    taxonomy
        .insert_categories(&categories)
        .await
        .expect("inserted");
    let error = taxonomy
        .insert_categories(&[new(None, "FOOD")])
        .await
        .expect_err("taken");
    assert_eq!(code(&error), "NAME_TAKEN");
    taxonomy
        .insert_categories(&[new(Some(food.id), "Food")])
        .await
        .expect("another level");

    let (first, second) = (account(user, "HDFC"), account(user, "ICICI"));
    accounts.insert(&first).await.expect("inserted");
    accounts.insert(&second).await.expect("inserted");
    let mut item = transaction(&first, &second, date(2024, 6, 1), 100);
    item.values.category_id = Some(food.id);
    item.values.subcategory_id = Some(groceries.id);
    let change = LedgerChange {
        insert: vec![item.clone()],
        ..LedgerChange::default()
    };
    ledger.apply(user, change).await.expect("inserted");

    let read = async || {
        ledger
            .find(user, &[item.id])
            .await
            .expect("found")
            .remove(0)
            .values
    };
    assert!(
        taxonomy
            .delete_category(user, groceries.id)
            .await
            .expect("deleted")
    );
    let values = read().await;
    assert_eq!(
        (values.category_id, values.subcategory_id),
        (Some(food.id), None)
    );
    assert!(
        taxonomy
            .delete_category(user, food.id)
            .await
            .expect("deleted")
    );
    assert_eq!(read().await.category_id, None);
    assert_eq!(taxonomy.categories(user).await.expect("list"), []);
    assert!(
        !taxonomy
            .delete_category(user, food.id)
            .await
            .expect("already gone")
    );
}

#[tokio::test]
async fn statement_files_are_never_replaced() {
    let books = Books::new();
    let accounts = &books.repositories.accounts;
    let statements = &books.repositories.statements;
    let user = OWNER;
    let bank = account(user, "HDFC");
    accounts.insert(&bank).await.expect("inserted");

    let period = "2024-06".parse().expect("period");
    let mut statement = Statement::new(user, bank.id, period, SystemClock.now());
    let pdf = b"%PDF-1.7 made up";
    let add =
        async |statement: &Statement, format| statements.add_file(statement, format, pdf).await;
    add(&statement, FileFormat::Pdf).await.expect("stored");
    statement.closing_balance = Some(-5);
    add(&statement, FileFormat::Csv)
        .await
        .expect("a second format");
    let error = add(&statement, FileFormat::Pdf).await.expect_err("exists");
    assert_eq!(code(&error), "STATEMENT_FILE_EXISTS");
    let twin = Statement::new(user, bank.id, period, SystemClock.now());
    let error = add(&twin, FileFormat::Pdf).await.expect_err("same period");
    assert_eq!(code(&error), "STATEMENT_FILE_EXISTS");

    let stored = statements.list(user, bank.id).await.expect("list");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].closing_balance, Some(-5));
    assert_eq!(stored[0].files.len(), 2);
    assert_eq!(stored[0].files[0].size, pdf.len() as u64);
    let read = statements.file(user, statement.id, FileFormat::Pdf);
    assert_eq!(read.await.expect("opens").as_deref(), Some(pdf.as_slice()));
}

#[tokio::test]
async fn words_of_any_length_are_found() {
    let books = Books::new();
    let (bank, shop) = (account(OWNER, "Bank"), account(OWNER, "Shop"));
    for account in [&bank, &shop] {
        let accounts = &books.repositories.accounts;
        accounts.insert(account).await.expect("inserted");
    }
    let texts = ["Zürich Café", "ab", "A\"B 100%", "x"];
    let insert = texts.map(|text| {
        let mut item = transaction(&bank, &shop, date(2024, 6, 1), 100);
        item.values.description = text.to_owned();
        item
    });
    let ledger = &books.repositories.ledger;
    let change = LedgerChange {
        insert: insert.into(),
        ..LedgerChange::default()
    };
    ledger.apply(OWNER, change).await.expect("inserted");
    for word in [
        "é", "FÉ", "ab", "b", "x", "xy", "a\"", "\"b", "0%", "%", "zür", "ich c", "q", "qq",
    ] {
        let filter = TransactionFilter {
            word: Some(word.to_owned()),
            ..TransactionFilter::default()
        };
        let page = PaginationOptions {
            limit: 10,
            offset: 0,
        };
        let found = ledger.list(OWNER, &filter, Some(page)).await;
        let found = found.expect("listed");
        let count = texts
            .iter()
            .filter(|text| text.to_lowercase().contains(&word.to_lowercase()))
            .count();
        assert_eq!(found.items.len(), count, "{word}");
        assert_eq!(found.total, count as u64, "{word}");
    }
}

#[tokio::test]
async fn the_file_shows_nothing_and_opens_only_with_its_key() {
    let books = Books::new();
    let bank = account(OWNER, "HDFC");
    let accounts = &books.repositories.accounts;
    accounts.insert(&bank).await.expect("inserted");
    let path = books.folder.path().join("books.db");
    for file in Store::files(&path) {
        let content = std::fs::read(file).expect("there");
        let shows = |text: &[u8]| content.windows(text.len()).any(|part| part == text);
        assert!(!shows(b"1234567890") && !shows(b"HDFC") && !shows(b"SQLite"));
    }
    assert!(Store::open(&path, &[8; 32], OWNER).is_err());
    let again = Store::open(&path, &KEY, OWNER).expect("opens again");
    let accounts = again.repositories().accounts;
    assert_eq!(accounts.list(OWNER).await.expect("list"), [bank]);
}

#[tokio::test]
async fn an_account_takes_its_records_with_it() {
    let books = Books::new();
    let repositories = &books.repositories;
    let (first, second) = (account(OWNER, "HDFC"), account(OWNER, "ICICI"));
    let now = SystemClock.now();
    for account in [&first, &second] {
        repositories
            .accounts
            .insert(account)
            .await
            .expect("inserted");
    }
    let period = "2024-06".parse().expect("period");
    let statement = Statement::new(OWNER, first.id, period, now);
    let added = repositories
        .statements
        .add_file(&statement, FileFormat::Pdf, b"%PDF");
    added.await.expect("stored");
    let change = LedgerChange {
        insert: vec![transaction(&first, &second, date(2024, 6, 1), 100)],
        ..LedgerChange::default()
    };
    repositories
        .ledger
        .apply(OWNER, change)
        .await
        .expect("inserted");
    let job = SyncJob::new(OWNER, first.id, now);
    repositories.jobs.insert(&job).await.expect("queued");

    repositories
        .accounts
        .delete(OWNER, first.id)
        .await
        .expect("deleted");
    let left = repositories.ledger.balances(OWNER, date(2030, 1, 1)).await;
    assert_eq!(left.expect("balances").len(), 0);
    let filter = TransactionFilter {
        word: Some("payment".to_owned()),
        ..TransactionFilter::default()
    };
    let found = repositories.ledger.list(OWNER, &filter, None).await;
    assert_eq!(found.expect("list").total, 0);
    let statements = repositories.statements.list(OWNER, first.id).await;
    assert_eq!(statements.expect("list"), []);
    assert_eq!(repositories.jobs.claim().await.expect("claim"), None);
}

#[tokio::test]
async fn sync_jobs_run_one_by_one() {
    let books = Books::new();
    let jobs = &books.repositories.jobs;
    let mut queued = Vec::new();
    for bank in ["HDFC", "ICICI"] {
        let account = account(OWNER, bank);
        books
            .repositories
            .accounts
            .insert(&account)
            .await
            .expect("inserted");
        let job = SyncJob::new(OWNER, account.id, SystemClock.now());
        jobs.insert(&job).await.expect("queued");
        queued.push(job);
    }
    let (first, second) = (&queued[0], &queued[1]);
    let again = SyncJob::new(OWNER, first.account_id, SystemClock.now());
    let error = jobs.insert(&again).await.expect_err("already queued");
    assert_eq!(code(&error), "SYNC_ACTIVE");

    let claim = async || jobs.claim().await.expect("claimed");
    let running = claim().await.expect("the first one");
    assert_eq!((running.id, running.attempts), (first.id, 1));
    assert_eq!(claim().await, None, "one runs at a time");
    assert_eq!(jobs.requeue().await.expect("requeued"), 1);
    let mut running = claim().await.expect("the first one again");
    assert_eq!((running.id, running.attempts), (first.id, 2));
    running.finish(None, SystemClock.now());
    jobs.finish(&running).await.expect("finished");
    let last = jobs.last_completed(OWNER, first.account_id).await;
    assert_eq!(last.expect("read").map(|job| job.id), Some(first.id));

    let mut cancelled = claim().await.expect("the second one");
    let now = SystemClock.now();
    jobs.cancel(OWNER, second.id, now).await.expect("cancelled");
    let progress = jobs.progress(second.id, &cancelled.report).await;
    assert!(!progress.expect("not saved"));
    cancelled.finish(None, now);
    jobs.finish(&cancelled).await.expect("no error");
    let stored = jobs.get(OWNER, second.id).await.expect("read");
    assert_eq!(stored.map(|job| job.status), Some(JobStatus::Cancelled));
    let later = SystemClock.now();
    assert_eq!(jobs.purge(later).await.expect("purged"), 2);
}

#[tokio::test]
async fn the_dashboard_adds_up_each_bucket() {
    let books = Books::new();
    let (first, second) = (account(OWNER, "HDFC"), account(OWNER, "ICICI"));
    for account in [&first, &second] {
        books
            .repositories
            .accounts
            .insert(account)
            .await
            .expect("inserted");
    }
    let days = [(3, 100), (9, 20), (10, 5)];
    let change = LedgerChange {
        insert: days
            .map(|(day, amount)| transaction(&first, &second, date(2024, 6, day), amount))
            .into(),
        ..LedgerChange::default()
    };
    books
        .repositories
        .ledger
        .apply(OWNER, change)
        .await
        .expect("inserted");
    let june = DateRange {
        from: date(2024, 6, 4),
        to: date(2024, 6, 30),
    };
    for (range, bucket, expected) in [
        (None, Bucket::Month, vec![(date(2024, 6, 1), 125, 3)]),
        // Weeks start on Monday.
        (
            None,
            Bucket::Week,
            vec![(date(2024, 6, 3), 120, 2), (date(2024, 6, 10), 5, 1)],
        ),
        (
            Some(june),
            Bucket::Day,
            vec![(date(2024, 6, 9), 20, 1), (date(2024, 6, 10), 5, 1)],
        ),
    ] {
        let groups = books.repositories.dashboard.groups(OWNER, range, bucket);
        let mut found: Vec<_> = (groups.await.expect("groups").iter())
            .map(|group| (group.bucket_start, group.amount, group.count))
            .collect();
        found.sort_unstable();
        assert_eq!(found, expected);
    }
}

#[tokio::test]
async fn a_backup_replaces_everything_or_nothing() {
    let books = Books::new();
    let repositories = &books.repositories;
    let now = SystemClock.now();
    let (first, second) = (account(OWNER, "HDFC"), account(OWNER, "ICICI"));
    for account in [&first, &second] {
        repositories
            .accounts
            .insert(account)
            .await
            .expect("inserted");
    }
    let period = "2024-06".parse().expect("period");
    let statement = Statement::new(OWNER, first.id, period, now);
    let added = repositories
        .statements
        .add_file(&statement, FileFormat::Pdf, b"%PDF");
    added.await.expect("stored");
    let change = LedgerChange {
        insert: vec![transaction(&first, &second, date(2024, 6, 1), 100)],
        ..LedgerChange::default()
    };
    repositories
        .ledger
        .apply(OWNER, change)
        .await
        .expect("inserted");
    let backup = &repositories.backup;
    let saved = backup.read(OWNER).await.expect("read");
    assert_eq!((saved.accounts.len(), saved.transactions.len()), (2, 1));

    let mut broken = saved.clone();
    broken.accounts.pop();
    broken.transactions[0].values.destination_account_id = Uuid::now_v7();
    assert!(backup.replace(OWNER, &broken).await.is_err());
    let restoration = backup.replace(OWNER, &saved).await;
    drop(restoration.expect("not committed"));
    assert_eq!(backup.read(OWNER).await.expect("read"), saved);

    let mut restoration = backup.replace(OWNER, &saved).await.expect("replaced");
    let file = &saved.statements[0];
    let added = restoration.add_file(file, FileFormat::Pdf, b"%PDF").await;
    added.expect("stored");
    restoration.commit().await.expect("committed");
    assert_eq!(backup.read(OWNER).await.expect("read"), saved);
    let file = repositories
        .statements
        .file(OWNER, file.id, FileFormat::Pdf);
    assert_eq!(
        file.await.expect("read").as_deref(),
        Some(b"%PDF".as_slice())
    );
}

/// With `MEASURE_FOLDER` the books stay there for the next run.
/// `MEASURE=2000000 cargo test --release -p networthdb-device --lib -- --ignored --nocapture measure`
#[tokio::test]
#[ignore = "takes minutes; prints how long a large account takes"]
async fn measure() {
    let count: usize = std::env::var("MEASURE")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(200_000);
    let temporary = TempDir::new().expect("a folder");
    let folder = std::env::var_os("MEASURE_FOLDER").map(std::path::PathBuf::from);
    let path = folder
        .as_deref()
        .unwrap_or(temporary.path())
        .join("books.db");
    let is_new = !path.exists();
    let repositories = &Store::open(&path, &KEY, OWNER)
        .expect("opens")
        .repositories();
    let mut accounts = vec![
        Account::system(
            OWNER,
            AccountType::Expense,
            SystemClock.now(),
            date(2000, 1, 1),
        ),
        Account::system(
            OWNER,
            AccountType::Revenue,
            SystemClock.now(),
            date(2000, 1, 1),
        ),
    ];
    accounts.extend((0..10).map(|number| account(OWNER, &format!("Bank {number}"))));
    if !is_new {
        accounts = repositories.accounts.list(OWNER).await.expect("listed");
        accounts.sort_by_key(|account| account.account_type.is_instrument());
    }
    for account in accounts.iter().filter(|_| is_new) {
        repositories
            .accounts
            .insert(account)
            .await
            .expect("inserted");
    }
    let mut seed = 42_u64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % below as u64).unwrap_or(0)
    };
    let clock = std::time::Instant::now();
    let mut left = if is_new { count } else { 0 };
    while left > 0 {
        let size = left.min(50_000);
        let mut insert = Vec::with_capacity(size);
        for _ in 0..size {
            let bank = &accounts[2 + random(10)];
            let other = &accounts[random(2)];
            let (source, target) = if random(5) > 0 {
                (bank, other)
            } else {
                (other, bank)
            };
            let day = date(2000, 1, 1).saturating_add(jiff::Span::new().days(random(9_800) as i64));
            let mut item = transaction(source, target, day, 100 + random(5_000_000) as i64);
            item.values.description = format!(
                "UPI-{:x}-MERCHANT {}-{:08x}@OKBANK-PAYMENT FOR ORDER",
                random(1 << 40),
                random(20_000),
                random(1 << 32)
            );
            insert.push(item);
        }
        let change = LedgerChange {
            insert,
            ..LedgerChange::default()
        };
        repositories
            .ledger
            .apply(OWNER, change)
            .await
            .expect("inserted");
        left -= size;
    }
    let mut lines = vec![format!("write {count}: {:?}", clock.elapsed())];
    let size = std::fs::metadata(&path).expect("there").len();
    lines.push(format!("file: {} MB", size / 1_000_000));

    let all = TransactionFilter::default;
    let words = |word: &str| TransactionFilter {
        word: Some(word.to_owned()),
        ..all()
    };
    let bank = Some(accounts[3].id);
    let page = PaginationOptions {
        limit: 50,
        offset: 0,
    };
    for (name, filter) in [
        ("newest, first after the start", all()),
        ("newest", all()),
        (
            "one account",
            TransactionFilter {
                account_id: bank,
                ..all()
            },
        ),
        ("every row: payment for", words("payment for")),
        ("rare: merchant 1234-", words("MERCHANT 1234-")),
        ("none: xyzzy", words("xyzzy")),
        ("common pieces: okbank-pay", words("okbank-pay")),
        ("two letters: ab", words("ab")),
        ("two letters, none: qq", words("qq")),
        (
            "word, account, dates, amounts",
            TransactionFilter {
                account_id: bank,
                range: Some(DateRange {
                    from: date(2010, 1, 1),
                    to: date(2012, 1, 1),
                }),
                amount_min: Some(10_000),
                ..words("merchant 12")
            },
        ),
        (
            "common word, account",
            TransactionFilter {
                account_id: bank,
                ..words("payment")
            },
        ),
        (
            "uncategorized",
            TransactionFilter {
                uncategorized_spend: true,
                ..all()
            },
        ),
        (
            "amount",
            TransactionFilter {
                amount_min: Some(4_990_000),
                ..all()
            },
        ),
    ] {
        let clock = std::time::Instant::now();
        let found = repositories.ledger.list(OWNER, &filter, Some(page)).await;
        let total = found.expect("list").total;
        lines.push(format!("{name}: {:?} for {total}", clock.elapsed()));
    }
    let clock = std::time::Instant::now();
    let groups = repositories.dashboard.groups(OWNER, None, Bucket::Month);
    groups.await.expect("groups");
    lines.push(format!("dashboard, all time: {:?}", clock.elapsed()));
    let clock = std::time::Instant::now();
    let balances = repositories.ledger.balances(OWNER, date(2030, 1, 1));
    balances.await.expect("balances");
    lines.push(format!("balances: {:?}", clock.elapsed()));
    let clock = std::time::Instant::now();
    let account = accounts[3].id;
    let filter = TransactionFilter {
        account_id: bank,
        ..all()
    };
    let totals = repositories.ledger.totals(OWNER, account, &filter);
    totals.await.expect("totals");
    lines.push(format!("totals of an account: {:?}", clock.elapsed()));
    use std::io::Write;
    writeln!(std::io::stdout(), "{}", lines.join("\n")).expect("printed");
}
