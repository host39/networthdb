use std::sync::Arc;
use std::time::Duration;

use jiff::civil::{Date, date};
use networthdb_core::domains::accounts::entities::{
    Account, AccountDraft, AccountSecrets, AccountType,
};
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::domains::encryption::entities::{Phase, RecordKind, SealedChange};
use networthdb_core::domains::encryption::repositories::SealedRepository;
use networthdb_core::domains::encryption::services::EncryptionService;
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::ledger::repositories::{
    AccountTotals, LedgerChange, LedgerRepository, TransactionFilter,
};
use networthdb_core::domains::mail::entities::{
    ImapSettings, JobStatus, MailSource, SettingsDraft, SourceDraft, SourceSettings, SyncJob,
};
use networthdb_core::domains::mail::repositories::{MailSourceRepository, SyncJobRepository};
use networthdb_core::domains::statements::entities::{FileFormat, MailedStatement, Statement};
use networthdb_core::domains::statements::repositories::{
    NewStatementFile, StatementChange, StatementRepository,
};
use networthdb_core::domains::taxonomy::entities::{Category, Tag};
use networthdb_core::domains::taxonomy::repositories::TaxonomyRepository;
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{Clock, PaginationOptions, SecretBox, SystemClock};
use networthdb_security::AesSecretBox;

use super::*;
use crate::testing::TestDatabase;

const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn secrets() -> Arc<dyn SecretBox> {
    Arc::new(AesSecretBox::parse(KEY).expect("key"))
}

fn account(user: UserId, bank: &str) -> Account {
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

fn transaction(source: &Account, target: &Account, on: Date, amount: i64) -> Transaction {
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

fn code(error: &DomainError) -> &str {
    error.code()
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn finish_seal_checks_the_records_after_a_takeover() {
    let database = TestDatabase::migrated().await;
    let user = database.user("owner").await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let sealed = Arc::new(SqlxSealedRepository::new(database.pool.clone()));
    let sources = Arc::new(SqlxMailSourceRepository::new(
        database.pool.clone(),
        secrets(),
    ));
    let service = Arc::new(EncryptionService::new(sealed.clone(), sources));
    let account = account(user, "HDFC");
    accounts.insert(&account).await.expect("account inserted");
    assert!(sealed.seal(user).await.expect("sealing started"));
    let record = SealedChange {
        kind: RecordKind::Account as i16,
        id: account.id,
        kid: "test-key".to_owned(),
        sealed: vec![1],
        base: 0,
    };
    sealed
        .write(user, std::slice::from_ref(&record))
        .await
        .expect("record written");

    // Hold the changes made when another device starts sealing from the beginning.
    let mut takeover = database.pool.begin().await.expect("transaction started");
    let holder: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *takeover)
        .await
        .expect("backend pid");
    for sql in [
        "UPDATE sealed_accounts SET phase = 'sealing' WHERE user_id = $1",
        "DELETE FROM sealed_records WHERE user_id = $1",
    ] {
        sqlx::query(sql)
            .bind(user.uuid())
            .execute(&mut *takeover)
            .await
            .expect("takeover staged");
    }

    let finishing = tokio::spawn({
        let service = service.clone();
        async move { service.finish_seal(user).await }
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM pg_stat_activity
                 WHERE datname = current_database() AND $1 = ANY(pg_blocking_pids(pid)))",
            )
            .bind(holder)
            .fetch_one(&database.pool)
            .await
            .expect("lock status");
            if waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("finish waits for takeover");
    takeover.commit().await.expect("takeover committed");
    let error = finishing
        .await
        .expect("finish joined")
        .expect_err("missing record");
    assert_eq!(error.code(), "RECORDS_MISSING");
    assert_eq!(
        accounts.get(user, account.id).await.expect("read"),
        Some(account)
    );

    sealed.write(user, &[record]).await.expect("record written");
    service.finish_seal(user).await.expect("finish succeeds");
    service
        .finish_seal(user)
        .await
        .expect("finish is idempotent");
    assert_eq!(
        sealed
            .state(user)
            .await
            .expect("read")
            .expect("state")
            .phase,
        Phase::Sealed
    );
    assert!(accounts.list(user).await.expect("list").is_empty());
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn statement_mail_waits_sealed_for_its_owner() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let statements = SqlxStatementRepository::new(database.pool.clone(), secrets());
    let user = database.user("owner").await;
    let other = database.user("other").await;
    let bank = account(user, "Kotak");
    accounts.insert(&bank).await.expect("account");
    let mail = MailedStatement {
        id: Uuid::now_v7(),
        name: "test-statement.pdf".to_owned(),
        sender: "statement@bank.example".to_owned(),
        sent: None,
        annual: false,
        month: None,
    };
    let content = b"private attachment".to_vec();
    let stage = async || {
        statements
            .stage_mail(user, bank.id, mail.clone(), [4; 32], content.clone())
            .await
    };
    assert!(stage().await.expect("staged"));
    assert!(!stage().await.expect("duplicate"));
    assert_eq!(
        statements
            .pending_mail(user, bank.id)
            .await
            .expect("list")
            .as_slice(),
        std::slice::from_ref(&mail)
    );
    assert!(
        statements
            .pending_mail(other, bank.id)
            .await
            .expect("not the owner")
            .is_empty()
    );
    assert!(
        statements
            .mailed_file(other, bank.id, mail.id)
            .await
            .expect("not the owner")
            .is_none()
    );
    assert!(
        !statements
            .discard_mail(other, bank.id, mail.id)
            .await
            .expect("not the owner")
    );
    assert_eq!(
        statements
            .mailed_file(user, bank.id, mail.id)
            .await
            .expect("opens"),
        Some((mail.clone(), content.clone()))
    );
    let (info, sealed): (Vec<u8>, Vec<u8>) =
        sqlx::query_as("SELECT info, content FROM statement_mail")
            .fetch_one(&database.pool)
            .await
            .expect("sealed");
    assert!(
        !info
            .windows(mail.sender.len())
            .any(|part| part == mail.sender.as_bytes())
    );
    assert!(!sealed.windows(content.len()).any(|part| part == content));
    assert!(
        statements
            .discard_mail(user, bank.id, mail.id)
            .await
            .expect("discarded")
    );
    assert!(
        statements
            .list(user, bank.id)
            .await
            .expect("list")
            .is_empty()
    );
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn cancelled_statement_import_leaves_no_files_or_duplicate_rows() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let statements = SqlxStatementRepository::new(database.pool.clone(), secrets());
    let ledger = SqlxLedgerRepository::new(database.pool.clone());
    let user = database.user("owner").await;
    let (bank, other) = (account(user, "Bank"), account(user, "Other"));
    for account in [&bank, &other] {
        accounts.insert(account).await.expect("inserted");
    }
    let bank = accounts
        .get(user, bank.id)
        .await
        .expect("read")
        .expect("bank");
    let statement = Statement::new(
        user,
        bank.id,
        "2024-06".parse().expect("period"),
        SystemClock.now(),
    );
    let import = TransactionImport::new(user, bank.id, SystemClock.now());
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
    let mut lock = database.pool.begin().await.expect("lock connection");
    sqlx::query("LOCK TABLE transactions IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .expect("lock transactions");
    let upload = {
        let (statements, bank, plan) = (statements.clone(), bank.clone(), plan());
        tokio::spawn(async move { statements.apply(&bank, plan).await })
    };
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM pg_locks WHERE relation = 'transactions'::regclass
                 AND database = (SELECT oid FROM pg_database WHERE datname = current_database())
                 AND NOT granted)",
            )
            .fetch_one(&database.pool)
            .await
            .expect("database progress");
            if waiting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("import started writing transactions");
    assert!(
        statements
            .list(user, bank.id)
            .await
            .expect("list")
            .is_empty()
    );
    upload.abort();
    assert!(
        upload
            .await
            .expect_err("request was cancelled")
            .is_cancelled()
    );
    lock.rollback().await.expect("unlock");

    statements.apply(&bank, plan()).await.expect("retry");
    let stored = statements.list(user, bank.id).await.expect("list");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].files.len(), 1);
    assert_eq!(stored[0].import_id, Some(import.id));
    assert_eq!(
        ledger
            .list(user, &TransactionFilter::default(), None)
            .await
            .expect("ledger")
            .total,
        1
    );
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn accounts_are_sealed_and_belong_to_their_owner() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let (owner, other) = (database.user("owner").await, database.user("other").await);
    let mine = account(owner, "HDFC");
    accounts.insert(&mine).await.expect("inserted");

    assert_eq!(
        accounts.get(owner, mine.id).await.expect("read"),
        Some(mine.clone())
    );
    assert_eq!(accounts.get(other, mine.id).await.expect("read"), None);
    accounts.delete(other, mine.id).await.expect("no error");
    assert_eq!(accounts.list(owner).await.expect("list").len(), 1);

    let stored: Vec<u8> = sqlx::query_scalar("SELECT secrets FROM accounts")
        .fetch_one(&database.pool)
        .await
        .expect("sealed");
    let shows = |text: &[u8]| stored.windows(text.len()).any(|part| part == text);
    assert!(!shows(b"1234567890") && !shows(b"password"));

    let moved = account(owner, "ICICI");
    accounts.insert(&moved).await.expect("inserted");
    sqlx::query("UPDATE accounts SET secrets = $1 WHERE id = $2")
        .bind(stored)
        .bind(moved.id)
        .execute(&database.pool)
        .await
        .expect("copied");
    assert!(
        accounts.get(owner, moved.id).await.is_err(),
        "copied secrets open"
    );

    let now = SystemClock.now();
    let system = Account::system(owner, AccountType::Unknown, now, SystemClock.today());
    let again = Account::system(owner, AccountType::Unknown, now, SystemClock.today());
    for system in [system, again] {
        accounts
            .insert_missing_system(&[system])
            .await
            .expect("kept once");
    }
    accounts.delete(owner, moved.id).await.expect("deleted");
    assert_eq!(accounts.list(owner).await.expect("list").len(), 2);
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn ledger_filters_pages_and_sums() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let ledger = SqlxLedgerRepository::new(database.pool.clone());
    let taxonomy = SqlxTaxonomyRepository::new(database.pool.clone());
    let user = database.user("owner").await;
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
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn ledger_changes_apply_as_one() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let ledger = SqlxLedgerRepository::new(database.pool.clone());
    let user = database.user("owner").await;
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

    let foreign = account(database.user("other").await, "HDFC");
    accounts.insert(&foreign).await.expect("inserted");
    let mut stolen = transaction(&first, &second, date(2024, 6, 2), 1);
    stolen.values.destination_account_id = foreign.id;
    let change = LedgerChange {
        insert: vec![stolen],
        ..LedgerChange::default()
    };
    let error = ledger
        .apply(user, change)
        .await
        .expect_err("not the owner's");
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
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn a_statement_enters_the_ledger_once_when_synced_twice_at_once() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let ledger = SqlxLedgerRepository::new(database.pool.clone());
    let statements = SqlxStatementRepository::new(database.pool.clone(), secrets());
    let user = database.user("owner").await;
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
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn names_are_unique_and_deleted_categories_leave_the_ledger() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let ledger = SqlxLedgerRepository::new(database.pool.clone());
    let taxonomy = SqlxTaxonomyRepository::new(database.pool.clone());
    let user = database.user("owner").await;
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
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn statement_files_are_sealed_and_never_replaced() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let statements = SqlxStatementRepository::new(database.pool.clone(), secrets());
    let user = database.user("owner").await;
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
    let read = async |user| statements.file(user, statement.id, FileFormat::Pdf).await;
    assert_eq!(
        read(user).await.expect("opens").as_deref(),
        Some(pdf.as_slice())
    );
    let other = database.user("other").await;
    assert_eq!(read(other).await.expect("no error"), None);
    let sealed: Vec<u8> = sqlx::query_scalar("SELECT content FROM statement_files LIMIT 1")
        .fetch_one(&database.pool)
        .await
        .expect("content");
    assert!(!sealed.windows(4).any(|part| part == b"%PDF"));
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn mail_sources_are_sealed_and_belong_to_their_owner() {
    let database = TestDatabase::migrated().await;
    let sources = SqlxMailSourceRepository::new(database.pool.clone(), secrets());
    let (owner, other) = (database.user("owner").await, database.user("other").await);
    let draft = SourceDraft {
        label: "Mail".to_owned(),
        settings: SettingsDraft::Imap {
            host: "mail.example".to_owned(),
            port: 993,
            username: "someone".to_owned(),
            password: Some("mail password".to_owned()),
            folder: "INBOX".to_owned(),
        },
    };
    let mut source = MailSource::new(owner, draft, SystemClock.now()).expect("valid");
    sources.save(&source).await.expect("inserted");
    source.label = "Home".to_owned();
    sources.save(&source).await.expect("updated");
    sources.delete(other, source.id).await.expect("no error");
    assert_eq!(sources.list(owner).await.expect("list"), [source.clone()]);
    assert_eq!(sources.list(other).await.expect("list"), []);
    assert!(matches!(
        &source.settings,
        SourceSettings::Imap(ImapSettings { password, .. }) if password == "mail password"
    ));

    let stored: Vec<u8> = sqlx::query_scalar("SELECT settings FROM mail_sources")
        .fetch_one(&database.pool)
        .await
        .expect("sealed");
    for text in ["someone", "mail password"] {
        let mut parts = stored.windows(text.len());
        assert!(!parts.any(|part| part == text.as_bytes()));
    }

    let stolen = MailSource {
        user_id: other,
        ..source.clone()
    };
    assert!(sources.save(&stolen).await.is_err());
    sources.delete(owner, source.id).await.expect("deleted");
    assert_eq!(sources.list(owner).await.expect("list"), []);
    database.drop().await;
}

#[tokio::test]
#[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
async fn sync_jobs_run_one_by_one_for_each_owner() {
    let database = TestDatabase::migrated().await;
    let accounts = SqlxAccountRepository::new(database.pool.clone(), secrets());
    let jobs = SqlxSyncJobRepository::new(database.pool.clone());
    let mut queued = Vec::new();
    for (user, bank) in [("owner", "HDFC"), ("owner", "ICICI"), ("other", "HDFC")] {
        let user = match queued.first() {
            Some((job, _)) if user == "owner" => SyncJob::clone(job).user_id,
            _ => database.user(user).await,
        };
        let account = account(user, bank);
        accounts.insert(&account).await.expect("inserted");
        let job = SyncJob::new(user, account.id, SystemClock.now());
        jobs.insert(&job).await.expect("queued");
        queued.push((job, account));
    }
    let (first, second, foreign) = (&queued[0].0, &queued[1].0, &queued[2].0);
    let again = SyncJob::new(first.user_id, first.account_id, SystemClock.now());
    let error = jobs.insert(&again).await.expect_err("already queued");
    assert_eq!(code(&error), "SYNC_ACTIVE");

    let claim = async || jobs.claim().await.expect("claimed");
    let mut running = claim().await.expect("the first one");
    assert_eq!((running.id, running.attempts), (first.id, 1));
    assert_eq!(claim().await.map(|job| job.id), Some(foreign.id));
    assert_eq!(claim().await, None, "the owner has one running");

    running.report.found = 3;
    let progress = jobs.progress(running.id, &running.report).await;
    assert!(progress.expect("saved"));
    assert_eq!(jobs.requeue().await.expect("requeued"), 2);
    let mut running = claim().await.expect("the first one again");
    assert_eq!((running.id, running.attempts), (first.id, 2));
    assert_eq!(running.report.found, 3);
    running.finish(None, SystemClock.now());
    jobs.finish(&running).await.expect("finished");
    let last = jobs.last_completed(first.user_id, first.account_id).await;
    assert_eq!(last.expect("read").map(|job| job.id), Some(first.id));

    let mut cancelled = claim().await.expect("the second one");
    assert_eq!(cancelled.id, second.id);
    let now = SystemClock.now();
    jobs.cancel(foreign.user_id, second.id, now)
        .await
        .expect("no error");
    assert!(
        jobs.progress(second.id, &cancelled.report)
            .await
            .expect("saved")
    );
    jobs.cancel(first.user_id, second.id, now)
        .await
        .expect("cancelled");
    assert!(
        !jobs
            .progress(second.id, &cancelled.report)
            .await
            .expect("not saved")
    );
    cancelled.finish(None, now);
    jobs.finish(&cancelled).await.expect("no error");
    let stored = jobs.get(first.user_id, second.id).await.expect("read");
    assert_eq!(stored.map(|job| job.status), Some(JobStatus::Cancelled));
    assert_eq!(
        jobs.get(foreign.user_id, second.id).await.expect("read"),
        None
    );

    let listed = jobs.list(first.user_id, 10).await.expect("list");
    let ids: Vec<Uuid> = listed.iter().map(|job| job.id).collect();
    assert_eq!(ids, [second.id, first.id]);
    let later = SystemClock.now();
    assert_eq!(jobs.purge(later).await.expect("purged"), 2);
    // The other owner's job is queued, and goes with its account.
    accounts
        .delete(foreign.user_id, foreign.account_id)
        .await
        .expect("deleted");
    assert_eq!(claim().await, None);
    database.drop().await;
}
