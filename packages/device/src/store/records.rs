//! Records of any kind, and what goes with one that is deleted.

use std::collections::HashMap;

use jiff::Timestamp;
use networthdb_core::UserId;
use networthdb_core::domains::accounts::entities::Account;
pub use networthdb_core::domains::encryption::entities::RecordKind as Kind;
use networthdb_core::domains::ledger::entities::TransactionImport;
use networthdb_core::domains::mail::entities::MailSource;
use networthdb_core::domains::rules::entities::{Rule, RuleGroup};
use networthdb_core::domains::taxonomy::entities::{Category, Tag};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::store::error::{StoreResult, stale};
use crate::store::jobs;
use crate::store::statements::{self, StoredStatement};

/// The owner of records that do not leave the store.
pub const NOBODY: UserId = UserId::new(Uuid::nil());

/// A record that is kept as JSON.
pub trait Entity: DeserializeOwned + Serialize {
    const KIND: Kind;
    fn id(&self) -> Uuid;
    fn created_at(&self) -> Timestamp;
    fn set_owner(&mut self, user: UserId);
}

macro_rules! entity {
    ($type:ty, $kind:ident) => {
        impl Entity for $type {
            const KIND: Kind = Kind::$kind;

            fn id(&self) -> Uuid {
                self.id
            }

            fn created_at(&self) -> Timestamp {
                self.created_at
            }

            fn set_owner(&mut self, user: UserId) {
                self.user_id = user;
            }
        }
    };
}

entity!(Account, Account);
entity!(Category, Category);
entity!(Tag, Tag);
entity!(TransactionImport, Import);
entity!(RuleGroup, RuleGroup);
entity!(Rule, Rule);
entity!(MailSource, MailSource);

/// Every record of a kind, the oldest first.
pub fn all<T: Entity>(connection: &Connection, user: UserId) -> StoreResult<Vec<T>> {
    let mut query =
        connection.prepare_cached("SELECT value FROM records WHERE kind = ? AND live = 1")?;
    let mut rows = query.query([T::KIND as i64])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let mut item: T = serde_json::from_str(row.get_ref(0)?.as_str().map_err(text)?)?;
        item.set_owner(user);
        items.push(item);
    }
    items.sort_by_key(|item| (item.created_at(), item.id()));
    Ok(items)
}

fn text(error: rusqlite::types::FromSqlError) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

pub fn get<T: Entity>(connection: &Connection, user: UserId, id: Uuid) -> StoreResult<Option<T>> {
    let value: Option<String> = connection
        .prepare_cached("SELECT value FROM records WHERE kind = ? AND id = ? AND live = 1")?
        .query_row(params![T::KIND as i64, id], |row| row.get(0))
        .optional()?;
    let Some(value) = value else {
        return Ok(None);
    };
    let mut item: T = serde_json::from_str(&value)?;
    item.set_owner(user);
    Ok(Some(item))
}

/// Writes the record, new or changed.
pub fn put<T: Entity>(connection: &Connection, item: &T) -> StoreResult<i64> {
    let value = serde_json::to_string(item)?;
    touch(connection, T::KIND, item.id(), Some(&value))
}

/// Writes the record if it is still there.
pub fn replace<T: Entity>(connection: &Connection, item: &T) -> StoreResult<()> {
    if find(connection, T::KIND, item.id())?.is_some() {
        put(connection, item)?;
    }
    Ok(())
}

/// Marks a record as written here, and makes it if it is new.
pub fn touch(
    connection: &Connection,
    kind: Kind,
    id: Uuid,
    value: Option<&str>,
) -> StoreResult<i64> {
    let no = connection
        .prepare_cached(
            "INSERT INTO records (kind, id, version, rev, key, live, dirty, value)
             VALUES (?1, ?2, 0, 1, 0, 1, 2, ?3)
             ON CONFLICT DO UPDATE SET rev = rev + 1, live = 1, dirty = 2, value = ?3
             RETURNING no",
        )?
        .query_row(params![kind as i64, id, value], |row| row.get(0))?;
    Ok(no)
}

/// The number of a record that is not deleted.
pub fn find(connection: &Connection, kind: Kind, id: Uuid) -> StoreResult<Option<i64>> {
    let no = connection
        .prepare_cached("SELECT no FROM records WHERE kind = ? AND id = ? AND live = 1")?
        .query_row(params![kind as i64, id], |row| row.get(0))
        .optional()?;
    Ok(no)
}

/// Numbers of the records that others refer to, each looked up once.
pub struct Numbers<'a> {
    pub connection: &'a Connection,
    known: HashMap<(Kind, Uuid), i64>,
    /// Takes records that did not arrive yet.
    is_lenient: bool,
}

impl<'a> Numbers<'a> {
    /// Refuses a record that is not there.
    pub fn strict(connection: &'a Connection) -> Self {
        Self {
            connection,
            known: HashMap::new(),
            is_lenient: false,
        }
    }

    pub fn lenient(connection: &'a Connection) -> Self {
        Self {
            is_lenient: true,
            ..Self::strict(connection)
        }
    }

    pub fn get(&mut self, kind: Kind, id: Uuid) -> StoreResult<i64> {
        if let Some(no) = self.known.get(&(kind, id)) {
            return Ok(*no);
        }
        let no = if self.is_lenient {
            self.connection
                .prepare_cached(
                    "INSERT INTO records (kind, id, version, rev, key, live, dirty)
                     VALUES (?, ?, 0, 0, 0, 0, 0) ON CONFLICT DO UPDATE SET rev = rev
                     RETURNING no",
                )?
                .query_row(params![kind as i64, id], |row| row.get(0))?
        } else {
            find(self.connection, kind, id)?.ok_or_else(stale)?
        };
        self.known.insert((kind, id), no);
        Ok(no)
    }

    pub fn get_some(&mut self, kind: Kind, id: Option<Uuid>) -> StoreResult<Option<i64>> {
        id.map(|id| self.get(kind, id)).transpose()
    }
}

/// Ids behind the numbers, each looked up once.
pub struct Ids<'a> {
    connection: &'a Connection,
    known: HashMap<i64, Uuid>,
}

impl<'a> Ids<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self {
            connection,
            known: HashMap::new(),
        }
    }

    pub fn get(&mut self, no: i64) -> StoreResult<Uuid> {
        if let Some(id) = self.known.get(&no) {
            return Ok(*id);
        }
        let id = self.once(no)?;
        self.known.insert(no, id);
        Ok(id)
    }

    /// For the id of a transaction, which nothing refers to.
    pub fn once(&self, no: i64) -> StoreResult<Uuid> {
        let id = self
            .connection
            .prepare_cached("SELECT id FROM records WHERE no = ?")?
            .query_row([no], |row| row.get(0))?;
        Ok(id)
    }

    pub fn get_some(&mut self, no: Option<i64>) -> StoreResult<Option<Uuid>> {
        no.map(|no| self.get(no)).transpose()
    }
}

/// Deletes the record and what cannot be without it. `false` when there is none.
pub fn delete(connection: &Connection, kind: Kind, id: Uuid) -> StoreResult<bool> {
    let Some(no) = find(connection, kind, id)? else {
        return Ok(false);
    };
    if kind == Kind::Statement {
        statements::drop_files(connection, id)?;
    }
    bury(connection, no)?;
    release(connection, kind, no, id)?;
    Ok(true)
}

fn bury(connection: &Connection, no: i64) -> StoreResult<()> {
    connection
        .prepare_cached(
            "UPDATE records SET rev = rev + 1, live = 0, dirty = 2, value = NULL WHERE no = ?",
        )?
        .execute([no])?;
    Ok(())
}

/// Deletes or changes the records that refer to one that is gone.
pub fn release(connection: &Connection, kind: Kind, no: i64, id: Uuid) -> StoreResult<()> {
    match kind {
        Kind::Account => {
            connection
                .prepare_cached("DELETE FROM statement_mail WHERE account_id = ?")?
                .execute([id])?;
            bury_transactions(connection, "source = ?", no)?;
            bury_transactions(connection, "destination = ?", no)?;
            for statement in all::<StoredStatement>(connection, NOBODY)? {
                if statement.statement.account_id == id {
                    delete(connection, Kind::Statement, statement.id())?;
                }
            }
            for import in all::<TransactionImport>(connection, NOBODY)? {
                if import.account_id == id {
                    delete(connection, Kind::Import, import.id)?;
                }
            }
            jobs::delete_of_account(connection, id)?;
        }
        Kind::Category => {
            for child in all::<Category>(connection, NOBODY)? {
                if child.parent_id == Some(id) {
                    delete(connection, Kind::Category, child.id)?;
                }
            }
            change_transactions(connection, "category = ?", no, |no| {
                connection
                    .prepare_cached(
                        "UPDATE transactions SET category = NULL, subcategory = NULL WHERE no = ?",
                    )?
                    .execute([no])
            })?;
            change_transactions(connection, "subcategory = ?", no, |no| {
                connection
                    .prepare_cached("UPDATE transactions SET subcategory = NULL WHERE no = ?")?
                    .execute([no])
            })?;
        }
        Kind::Tag => {
            let tagged = "no IN (SELECT transaction_no FROM transaction_tags WHERE tag = ?)";
            change_transactions(connection, tagged, no, |transaction| {
                connection
                    .prepare_cached(
                        "DELETE FROM transaction_tags WHERE transaction_no = ? AND tag = ?",
                    )?
                    .execute([transaction, no])
            })?;
        }
        Kind::Import => {
            bury_transactions(connection, "import = ?", no)?;
            for mut statement in all::<StoredStatement>(connection, NOBODY)? {
                if statement.statement.import_id == Some(id) {
                    statement.statement.import_id = None;
                    put(connection, &statement)?;
                }
            }
        }
        Kind::RuleGroup => {
            for rule in all::<Rule>(connection, NOBODY)? {
                if rule.group_id == id {
                    delete(connection, Kind::Rule, rule.id)?;
                }
            }
        }
        Kind::Transaction | Kind::Rule | Kind::Statement | Kind::MailSource | Kind::Settings => {}
    }
    Ok(())
}

fn numbers(connection: &Connection, condition: &str, no: i64) -> StoreResult<Vec<i64>> {
    let mut query =
        connection.prepare_cached(&format!("SELECT no FROM transactions WHERE {condition}"))?;
    let numbers = query.query_map([no], |row| row.get(0))?;
    Ok(numbers.collect::<Result<_, _>>()?)
}

fn change_transactions(
    connection: &Connection,
    condition: &str,
    no: i64,
    change: impl Fn(i64) -> rusqlite::Result<usize>,
) -> StoreResult<()> {
    for no in numbers(connection, condition, no)? {
        change(no)?;
        connection
            .prepare_cached("UPDATE records SET rev = rev + 1, dirty = 2 WHERE no = ?")?
            .execute([no])?;
    }
    Ok(())
}

fn bury_transactions(connection: &Connection, condition: &str, no: i64) -> StoreResult<()> {
    for no in numbers(connection, condition, no)? {
        bury(connection, no)?;
        forget_transaction(connection, no)?;
    }
    Ok(())
}

pub fn delete_transaction(connection: &Connection, id: Uuid) -> StoreResult<()> {
    if let Some(no) = find(connection, Kind::Transaction, id)? {
        bury(connection, no)?;
        forget_transaction(connection, no)?;
    }
    Ok(())
}

/// Removes what a transaction has beside its record.
pub fn forget_transaction(connection: &Connection, no: i64) -> StoreResult<()> {
    for sql in [
        "DELETE FROM transactions WHERE no = ?",
        "DELETE FROM transaction_tags WHERE transaction_no = ?",
        "DELETE FROM words WHERE rowid = ?",
    ] {
        connection.prepare_cached(sql)?.execute([no])?;
    }
    Ok(())
}
