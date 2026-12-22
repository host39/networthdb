use std::sync::Arc;

use jiff::civil::{Date, date};
use networthdb_core::domains::accounts::entities::{
    Account, AccountDraft, AccountSecrets, AccountType,
};
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::ledger::repositories::{
    AccountTotals, LedgerChange, LedgerRepository, TransactionFilter,
};
use networthdb_core::domains::statements::entities::{FileFormat, Statement};
use networthdb_core::domains::statements::repositories::StatementRepository;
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
        update: vec![item.clone(), gone],
        ..LedgerChange::default()
    };
    let error = ledger.apply(user, change).await.expect_err("one is gone");
    assert_eq!(code(&error), "STALE");
    let kept = ledger.find(user, &[item.id]).await.expect("found");
    assert_eq!(kept[0].values.amount, 100, "nothing changed");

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
