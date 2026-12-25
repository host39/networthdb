//! Several devices and a server that only keeps what they send.

use std::collections::HashMap;

use jiff::civil::date;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::ledger::entities::Transaction;
use networthdb_core::domains::ledger::repositories::{LedgerChange, TransactionFilter};
use networthdb_core::domains::statements::entities::{FileFormat, Statement};
use networthdb_core::domains::statements::repositories::StatementChange;
use networthdb_core::domains::taxonomy::entities::Tag;
use networthdb_core::{Clock, DomainResult, SystemClock};
use uuid::Uuid;

use super::*;
use crate::store::tests::{Books, OWNER, account, statement, transaction};
use networthdb_core::domains::encryption::entities::RecordKind as Kind;

const KID: &str = "first";

#[derive(Default)]
struct Server {
    version: i64,
    records: HashMap<(Kind, Uuid), (i64, String, String)>,
}

impl Server {
    async fn sync(&mut self, books: &Books, kid: &str) -> DomainResult<()> {
        let store = &books.store;
        for _ in 0..5 {
            loop {
                let last = store.standing(kid).await?.version;
                let mut records: Vec<_> = self
                    .records
                    .iter()
                    .filter(|(_, (version, ..))| *version > last)
                    .map(|((kind, id), (version, kid, content))| Incoming {
                        version: *version,
                        kind: *kind,
                        id: *id,
                        kid: kid.clone(),
                        content: serde_json::from_str(content).expect("content"),
                    })
                    .collect();
                records.sort_by_key(|record| record.version);
                records.truncate(3);
                let is_last = records.len() < 3;
                store
                    .receive(kid, records, is_last.then_some(self.version))
                    .await?;
                if is_last {
                    break;
                }
            }
            let records = store.pending(100).await?;
            if records.is_empty() {
                return Ok(());
            }
            let mut versions = Vec::new();
            for record in &records {
                let key = (record.kind, record.id);
                let known = self.records.get(&key).map_or(0, |(version, ..)| *version);
                if known != record.base {
                    versions.push(None);
                    continue;
                }
                self.version += 1;
                versions.push(Some(self.version));
                let content = serde_json::to_string(&record.content).expect("json");
                self.records
                    .insert(key, (self.version, kid.to_owned(), content));
            }
            let sent = records.iter().map(|record| (record.no, record.content.r));
            store.sent(kid, sent.collect(), versions).await?;
        }
        panic!("the sync does not come to an end");
    }
}

impl Books {
    async fn insert(&self, items: Vec<Transaction>) {
        let change = LedgerChange {
            insert: items,
            ..LedgerChange::default()
        };
        let ledger = &self.repositories.ledger;
        ledger.apply(OWNER, change).await.expect("inserted");
    }

    async fn update(&self, item: &Transaction, description: &str) {
        let ledger = &self.repositories.ledger;
        let mut item = ledger
            .find(OWNER, &[item.id])
            .await
            .expect("read")
            .pop()
            .expect("item");
        let seen = item.updated_at;
        item.values.description = description.to_owned();
        item.updated_at = Transaction::next_update(seen, SystemClock.now());
        let change = LedgerChange {
            update: vec![(item, seen)],
            ..LedgerChange::default()
        };
        ledger.apply(OWNER, change).await.expect("updated");
    }

    async fn descriptions(&self) -> Vec<String> {
        let filter = TransactionFilter::default();
        let list = self.repositories.ledger.list(OWNER, &filter, None);
        let items = list.await.expect("listed").items;
        let mut texts: Vec<_> = items
            .into_iter()
            .map(|item| item.values.description)
            .collect();
        texts.sort();
        texts
    }

    async fn everything(&self) -> networthdb_core::domains::backup::books::Books {
        let mut books = self.repositories.backup.read(OWNER).await.expect("read");
        books.transactions.sort_by_key(|item| item.id);
        books
    }
}

/// Two devices with the same accounts and one transaction.
async fn devices(server: &mut Server) -> (Books, Books, Account, Account, Transaction) {
    let (one, two) = (Books::new(), Books::new());
    let bank = account(OWNER, "Bank");
    let shop = account(OWNER, "Shop");
    for account in [&bank, &shop] {
        let accounts = &one.repositories.accounts;
        accounts.insert(account).await.expect("inserted");
    }
    let item = transaction(&bank, &shop, date(2024, 6, 1), 500);
    one.insert(vec![item.clone()]).await;
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    (one, two, bank, shop, item)
}

#[tokio::test]
async fn a_second_device_gets_everything() {
    let mut server = Server::default();
    let (one, two, bank, shop, item) = devices(&mut server).await;
    let tag = Tag::new(OWNER, "trip", SystemClock.now()).expect("a tag");
    one.repositories
        .taxonomy
        .insert_tag(&tag)
        .await
        .expect("inserted");
    let mut tagged = transaction(&bank, &shop, date(2024, 6, 2), 700);
    tagged.values.tag_ids = vec![tag.id];
    tagged.values.ref_no = Some("R1".to_owned());
    one.insert(vec![tagged]).await;
    let ledger = &one.repositories.ledger;
    let change = LedgerChange {
        delete: vec![(item.id, item.updated_at)],
        ..LedgerChange::default()
    };
    ledger.apply(OWNER, change).await.expect("deleted");
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    assert_eq!(one.everything().await, two.everything().await);
    assert_eq!(two.everything().await.transactions.len(), 1);
    // A new one gets the deleted record too, and nothing comes back.
    let three = Books::new();
    server.sync(&three, KID).await.expect("synced");
    assert_eq!(one.everything().await, three.everything().await);
    let standing = three.store.standing(KID).await.expect("standing");
    assert_eq!((standing.waiting, standing.is_complete), (0, true));
}

#[tokio::test]
async fn the_later_change_wins_and_a_deletion_over_both() {
    let mut server = Server::default();
    let (one, two, _, _, item) = devices(&mut server).await;
    one.update(&item, "earlier").await;
    two.update(&item, "later").await;
    // The later one arrives first, then the earlier one.
    server.sync(&two, KID).await.expect("synced");
    server.sync(&one, KID).await.expect("synced");
    assert_eq!(one.descriptions().await, ["later"]);
    one.update(&item, "earlier").await;
    two.update(&item, "later").await;
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    server.sync(&one, KID).await.expect("synced");
    assert_eq!(one.descriptions().await, ["later"]);
    assert_eq!(two.descriptions().await, ["later"]);

    let latest = one
        .repositories
        .ledger
        .find(OWNER, &[item.id])
        .await
        .expect("read");
    let change = LedgerChange {
        delete: vec![(item.id, latest[0].updated_at)],
        ..LedgerChange::default()
    };
    one.repositories
        .ledger
        .apply(OWNER, change)
        .await
        .expect("deleted");
    two.update(&item, "too late").await;
    server.sync(&two, KID).await.expect("synced");
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    assert!(one.descriptions().await.is_empty());
    assert!(two.descriptions().await.is_empty());
}

#[tokio::test]
async fn a_record_that_uses_a_deleted_one_goes_with_it() {
    let mut server = Server::default();
    let (one, two, bank, shop, _) = devices(&mut server).await;
    let accounts = &one.repositories.accounts;
    accounts.delete(OWNER, shop.id).await.expect("deleted");
    two.insert(vec![transaction(&bank, &shop, date(2024, 7, 1), 900)])
        .await;
    server.sync(&two, KID).await.expect("synced");
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    assert!(one.descriptions().await.is_empty());
    assert_eq!(one.everything().await, two.everything().await);
}

#[tokio::test]
async fn an_old_copy_from_the_server_changes_nothing() {
    let mut server = Server::default();
    let (one, two, _, _, item) = devices(&mut server).await;
    let key = (Kind::Transaction, item.id);
    let old = server.records[&key].clone();
    one.update(&item, "new").await;
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    server.version += 1;
    let replayed = (server.version, old.1, old.2);
    server.records.insert(key, replayed);
    server.sync(&two, KID).await.expect("synced");
    assert_eq!(two.descriptions().await, ["new"]);
    // And the right one is on the server again.
    assert!(server.records[&key].2.contains("new"));
}

#[tokio::test]
async fn a_withheld_record_deletes_nothing() {
    let mut server = Server::default();
    let (_, _, _, shop, _) = devices(&mut server).await;
    server.records.remove(&(Kind::Account, shop.id));
    let three = Books::new();
    let error = server.sync(&three, KID).await.expect_err("refused");
    assert_eq!(error.code(), "RECORDS_MISSING");
    let standing = three.store.standing(KID).await.expect("standing");
    assert_eq!((standing.changed, standing.is_complete), (0, false));
}

#[tokio::test]
async fn files_and_statements_of_two_devices_come_together() {
    let mut server = Server::default();
    let (one, two, bank, _, _) = devices(&mut server).await;
    let add = async |books: &Books, statement: &Statement, format| {
        let statements = &books.repositories.statements;
        let added = statements.add_file(statement, format, b"content").await;
        added.expect("added");
    };
    let june = statement(&bank, "2024-06");
    add(&one, &june, FileFormat::Pdf).await;
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    add(&one, &june, FileFormat::Csv).await;
    add(&two, &june, FileFormat::Xlsx).await;
    // Both read July on their own.
    add(&one, &statement(&bank, "2024-07"), FileFormat::Pdf).await;
    add(&two, &statement(&bank, "2024-07"), FileFormat::Pdf).await;
    for _ in 0..2 {
        server.sync(&one, KID).await.expect("synced");
        server.sync(&two, KID).await.expect("synced");
    }
    let mut lists = Vec::new();
    for books in [&one, &two] {
        let list = books.repositories.statements.list(OWNER, bank.id);
        lists.push(list.await.expect("listed"));
    }
    assert_eq!(lists[0], lists[1]);
    let files: Vec<_> = lists[0].iter().map(|item| item.files.len()).collect();
    assert_eq!(files, [3, 1]);
}

#[tokio::test]
async fn a_removed_statement_file_does_not_return_from_another_device() {
    let mut server = Server::default();
    let (one, two, bank, _, _) = devices(&mut server).await;
    let june = statement(&bank, "2024-06");
    let first = &one.repositories.statements;
    let second = &two.repositories.statements;
    for format in [FileFormat::Pdf, FileFormat::Csv] {
        first
            .add_file(&june, format, b"content")
            .await
            .expect("file");
    }
    server.sync(&one, KID).await.expect("synced");
    server.sync(&two, KID).await.expect("synced");
    second
        .add_file(&june, FileFormat::Xlsx, b"workbook")
        .await
        .expect("new format");

    let edit = StatementChange {
        before: first.list(OWNER, bank.id).await.expect("list"),
        remove_file: Some((june.id, FileFormat::Pdf)),
        ..StatementChange::default()
    };
    first.apply(&bank, edit).await.expect("deleted");
    for _ in 0..2 {
        server.sync(&one, KID).await.expect("synced");
        server.sync(&two, KID).await.expect("synced");
    }
    for statements in [first, second] {
        let list = statements.list(OWNER, bank.id).await.expect("list");
        assert!(list[0].has(FileFormat::Csv));
        assert!(list[0].has(FileFormat::Xlsx));
        assert!(!list[0].has(FileFormat::Pdf));
    }
    second
        .add_file(&june, FileFormat::Pdf, b"replacement PDF")
        .await
        .expect("new PDF");
    server.sync(&two, KID).await.expect("synced");
    server.sync(&one, KID).await.expect("synced");
    assert!(first.list(OWNER, bank.id).await.expect("list")[0].has(FileFormat::Pdf));
}

#[tokio::test]
async fn any_device_finishes_a_new_key() {
    let mut server = Server::default();
    let (one, two, ..) = devices(&mut server).await;
    one.store.use_key("second").await.expect("marked");
    // The first device stops after one record.
    let records = one.store.pending(1).await.expect("pending");
    let key = (records[0].kind, records[0].id);
    server.version += 1;
    let content = serde_json::to_string(&records[0].content).expect("json");
    server
        .records
        .insert(key, (server.version, "second".to_owned(), content));
    two.store.use_key("second").await.expect("marked");
    server.sync(&two, "second").await.expect("synced");
    assert!(server.records.values().all(|record| record.1 == "second"));
    server.sync(&one, "second").await.expect("synced");
    let standing = one.store.standing("second").await.expect("standing");
    assert_eq!(standing.waiting, 0);
    assert_eq!(one.everything().await, two.everything().await);
}
