//! What goes to the server and what comes from it, still in plaintext (docs/sync.md).

use jiff::Timestamp;
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::rules::entities::Rule;
use networthdb_core::domains::taxonomy::entities::Category;
use networthdb_core::{DomainError, DomainResult};
use rsauth::base64url;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::StoreResult;
use crate::store::ledger::{self, date_number, number_date};
use crate::store::records::{self, Entity, Kind, NOBODY, Numbers};
use crate::store::statements::{self, SYNCED, StoredStatement, TO_DELETE, TO_UPLOAD};

/// The version up to which the server's changes are here.
const VERSION: &str = "version";
/// Everything the server has was here once.
const COMPLETE: &str = "complete";
/// This device turns encryption on or off.
const TASK: &str = "task";

const CHANGED: i64 = 2;

/// What is sealed for a record. A deleted one has no value.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct Content {
    /// Counts the changes, so that the server cannot bring an old copy back.
    pub r: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<Value>,
}

/// A record that the server does not have like this.
#[derive(Debug)]
pub struct Outgoing {
    pub no: i64,
    pub base: i64,
    pub kind: Kind,
    pub id: Uuid,
    pub content: Content,
}

/// A record from the server, opened.
#[derive(Debug)]
pub struct Incoming {
    pub version: i64,
    pub kind: Kind,
    pub id: Uuid,
    pub kid: String,
    pub content: Content,
}

/// A file that the server does not have, or has and should not.
#[derive(Debug, PartialEq)]
pub enum FileTask {
    Upload(Uuid, Vec<u8>),
    /// Sealed with another key, or maybe not: nobody looked yet.
    Check(Uuid),
    Delete(Uuid),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Standing {
    pub version: i64,
    pub is_complete: bool,
    /// Records and files to send.
    pub waiting: u64,
    /// Those of them that are changes of the person.
    pub changed: u64,
}

/// What this device has started and must end.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    /// Fetch the plaintext, from the beginning.
    Start,
    TurnOn,
    TurnOff,
}

/// A transaction with short names, since there can be millions.
#[derive(Deserialize, Serialize)]
struct Compact {
    #[serde(rename = "d")]
    date: i64,
    #[serde(rename = "a")]
    amount: i64,
    #[serde(rename = "s")]
    source: Short,
    #[serde(rename = "t")]
    target: Short,
    #[serde(rename = "c", default, skip_serializing_if = "Option::is_none")]
    category: Option<Short>,
    #[serde(rename = "b", default, skip_serializing_if = "Option::is_none")]
    subcategory: Option<Short>,
    #[serde(rename = "i", default, skip_serializing_if = "Option::is_none")]
    import: Option<Short>,
    #[serde(rename = "g", default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<Short>,
    #[serde(rename = "f", default, skip_serializing_if = "Option::is_none")]
    ref_no: Option<String>,
    #[serde(rename = "n")]
    description: String,
    #[serde(rename = "m")]
    created: i64,
    #[serde(rename = "u")]
    updated: i64,
}

/// An id in 22 characters.
#[derive(Clone, Copy)]
struct Short(Uuid);

impl Serialize for Short {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&base64url::encode(self.0.as_bytes()))
    }
}

impl<'de> Deserialize<'de> for Short {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        base64url::decode(&text)
            .and_then(|bytes| Uuid::from_slice(&bytes).ok())
            .map(Self)
            .ok_or_else(|| serde::de::Error::custom("not an id"))
    }
}

impl From<&Transaction> for Compact {
    fn from(item: &Transaction) -> Self {
        let values = &item.values;
        Self {
            date: date_number(values.date),
            amount: values.amount,
            source: Short(values.source_account_id),
            target: Short(values.destination_account_id),
            category: values.category_id.map(Short),
            subcategory: values.subcategory_id.map(Short),
            import: item.import_id.map(Short),
            tags: values.tag_ids.iter().copied().map(Short).collect(),
            ref_no: values.ref_no.clone(),
            description: values.description.clone(),
            created: item.created_at.as_microsecond(),
            updated: item.updated_at.as_microsecond(),
        }
    }
}

impl Compact {
    fn transaction(self, id: Uuid) -> StoreResult<Transaction> {
        let time = |microseconds| Timestamp::from_microsecond(microseconds).map_err(damaged);
        Ok(Transaction {
            id,
            user_id: NOBODY,
            values: TransactionInput {
                date: number_date(self.date)?,
                amount: self.amount,
                source_account_id: self.source.0,
                destination_account_id: self.target.0,
                category_id: self.category.map(|id| id.0),
                subcategory_id: self.subcategory.map(|id| id.0),
                description: self.description,
                ref_no: self.ref_no,
                tag_ids: self.tags.into_iter().map(|id| id.0).collect(),
            },
            import_id: self.import.map(|id| id.0),
            created_at: time(self.created)?,
            updated_at: time(self.updated)?,
        })
    }
}

fn damaged(error: impl std::fmt::Display) -> DomainError {
    DomainError::internal("store.sync.record.damaged", error.to_string())
}

/// What the device knows of a record that the server sends.
struct Known {
    no: i64,
    version: i64,
    rev: i64,
    is_live: bool,
    dirty: i64,
}

fn meta<T: rusqlite::types::FromSql>(
    connection: &Connection,
    name: &str,
) -> StoreResult<Option<T>> {
    Ok(connection
        .prepare_cached("SELECT value FROM meta WHERE name = ?")?
        .query_row([name], |row| row.get(0))
        .optional()?)
}

fn set_meta(connection: &Connection, name: &str, value: impl rusqlite::ToSql) -> StoreResult<()> {
    connection
        .prepare_cached(
            "INSERT INTO meta (name, value) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
        )?
        .execute(params![name, value])?;
    Ok(())
}

fn key_number(connection: &Connection, kid: &str) -> StoreResult<i64> {
    Ok(connection
        .prepare_cached(
            "INSERT INTO keys (kid) VALUES (?) ON CONFLICT DO UPDATE SET kid = kid RETURNING no",
        )?
        .query_row([kid], |row| row.get(0))?)
}

fn value(connection: &Connection, kind: Kind, no: i64) -> StoreResult<Option<Value>> {
    if kind == Kind::Transaction {
        let item = ledger::get(connection, NOBODY, no)?;
        let compact = item.as_ref().map(Compact::from);
        return Ok(compact.map(serde_json::to_value).transpose()?);
    }
    let value: Option<String> = connection
        .prepare_cached("SELECT value FROM records WHERE no = ?")?
        .query_row([no], |row| row.get(0))?;
    Ok(value.as_deref().map(serde_json::from_str).transpose()?)
}

fn pending(connection: &Connection, limit: usize) -> StoreResult<Vec<Outgoing>> {
    let mut query = connection.prepare_cached(
        "SELECT no, kind, id, version, rev, live FROM records WHERE dirty > 0 LIMIT ?",
    )?;
    let mut rows = query.query([limit as i64])?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        let (no, is_live) = (row.get(0)?, row.get(5)?);
        let kind = Kind::from_number(row.get(1)?).ok_or_else(|| damaged("kind"))?;
        let v = if is_live {
            value(connection, kind, no)?
        } else {
            None
        };
        records.push(Outgoing {
            no,
            base: row.get(3)?,
            kind,
            id: row.get(2)?,
            content: Content { r: row.get(4)?, v },
        });
    }
    Ok(records)
}

/// Remembers which versions the server gave.
fn sent(
    connection: &Connection,
    kid: &str,
    records: &[(i64, i64)],
    versions: &[Option<i64>],
) -> StoreResult<()> {
    let key = key_number(connection, kid)?;
    for ((no, rev), version) in records.iter().zip(versions) {
        if let Some(version) = version {
            connection
                .prepare_cached(
                    "UPDATE records SET version = ?1, key = ?2,
                       dirty = CASE WHEN rev = ?3 THEN 0 ELSE 2 END WHERE no = ?4",
                )?
                .execute(params![version, key, rev, no])?;
        }
    }
    // Without changes of others in between there is nothing to fetch.
    let last: i64 = meta(connection, VERSION)?.unwrap_or(0);
    let first = versions.iter().flatten().min();
    let is_next = first == Some(&(last + 1)) && versions.iter().all(Option::is_some);
    if let Some(version) = versions.iter().flatten().max().filter(|_| is_next) {
        set_meta(connection, VERSION, version)?;
    }
    Ok(())
}

fn receive(connection: &Connection, kid: &str, records: &[Incoming]) -> StoreResult<()> {
    let current = key_number(connection, kid)?;
    let mut numbers = Numbers::lenient(connection);
    for record in records {
        let key = key_number(connection, &record.kid)?;
        let known = connection
            .prepare_cached(
                "SELECT no, version, rev, live, dirty FROM records WHERE kind = ? AND id = ?",
            )?
            .query_row(params![record.kind as i64, record.id], |row| {
                Ok(Known {
                    no: row.get(0)?,
                    version: row.get(1)?,
                    rev: row.get(2)?,
                    is_live: row.get(3)?,
                    dirty: row.get(4)?,
                })
            })
            .optional()?;
        if let Some(known) = known.filter(|known| known.rev > 0) {
            if record.version <= known.version {
                continue;
            }
            if known.dirty == CHANGED {
                if !is_remote_newer(connection, &known, record)? {
                    keep(connection, &known, record)?;
                    continue;
                }
            } else if record.content.r < known.rev {
                tracing::warn!(kind = record.kind.as_str(), "store.sync.record.older");
                keep(connection, &known, record)?;
                continue;
            }
        }
        accept(&mut numbers, record, key, key != current)?;
    }
    if let Some(last) = records.last() {
        set_meta(connection, VERSION, last.version)?;
    }
    Ok(())
}

/// Whether the change of another device wins over the one that is here. The later one does, and a
/// deletion over any other.
fn is_remote_newer(connection: &Connection, known: &Known, record: &Incoming) -> StoreResult<bool> {
    let Some(remote) = &record.content.v else {
        return Ok(true);
    };
    if !known.is_live {
        return Ok(false);
    }
    let here = value(connection, record.kind, known.no)?;
    Ok(here.is_none_or(|here| changed_at(remote) >= changed_at(&here)))
}

fn changed_at(value: &Value) -> Option<Timestamp> {
    match &value["u"] {
        Value::Null => value["updatedAt"].as_str()?.parse().ok(),
        time => Timestamp::from_microsecond(time.as_i64()?).ok(),
    }
}

/// Leaves the record as it is here and sends it as a change of the server's.
fn keep(connection: &Connection, known: &Known, record: &Incoming) -> StoreResult<()> {
    let rev = known.rev.max(record.content.r) + 1;
    connection
        .prepare_cached("UPDATE records SET version = ?, rev = ?, dirty = 2 WHERE no = ?")?
        .execute(params![record.version, rev, known.no])?;
    if record.kind == Kind::Statement
        && known.is_live
        && let Some(value) = &record.content.v
    {
        let remote: StoredStatement = serde_json::from_value(value.clone())?;
        let here: Option<StoredStatement> = records::get(connection, NOBODY, record.id)?;
        if let Some(mut here) = here
            && here.add_files_of(&remote)
        {
            know_files(connection, &here)?;
            let value = serde_json::to_string(&here)?;
            connection
                .prepare_cached("UPDATE records SET value = ? WHERE no = ?")?
                .execute(params![value, known.no])?;
        }
    }
    Ok(())
}

fn accept(
    numbers: &mut Numbers<'_>,
    record: &Incoming,
    key: i64,
    is_old_key: bool,
) -> StoreResult<()> {
    let connection = numbers.connection;
    let mut value = record.content.v.clone();
    let mut dirty = i64::from(is_old_key);
    let mut rev = record.content.r;
    if record.kind == Kind::Statement {
        let here: Option<StoredStatement> = records::get(connection, NOBODY, record.id)?;
        if let Some(remote) = &value {
            let mut remote: StoredStatement = serde_json::from_value(remote.clone())?;
            if here.is_some_and(|here| remote.add_files_of(&here)) {
                (dirty, rev) = (CHANGED, rev + 1);
                value = Some(serde_json::to_value(&remote)?);
            }
            know_files(connection, &remote)?;
        } else if here.is_some() {
            statements::drop_files(connection, record.id)?;
        }
    }
    let is_live = value.is_some();
    let (json, transaction) = match value {
        Some(value) if record.kind == Kind::Transaction => {
            let compact: Compact = serde_json::from_value(value)?;
            (None, Some(compact.transaction(record.id)?))
        }
        value => (value.map(|value| value.to_string()), None),
    };
    let no: i64 = connection
        .prepare_cached(
            "INSERT INTO records (kind, id, version, rev, key, live, dirty, value)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT DO UPDATE SET version = ?3, rev = ?4, key = ?5, live = ?6, dirty = ?7,
               value = ?8
             RETURNING no",
        )?
        .query_row(
            params![
                record.kind as i64,
                record.id,
                record.version,
                rev,
                key,
                is_live,
                dirty,
                json
            ],
            |row| row.get(0),
        )?;
    if let Some(transaction) = transaction {
        ledger::write(numbers, no, &transaction)?;
    } else if record.kind == Kind::Transaction {
        records::forget_transaction(connection, no)?;
    }
    Ok(())
}

/// Files that the server has are fetched when someone opens them.
fn know_files(connection: &Connection, stored: &StoredStatement) -> StoreResult<()> {
    for blob in &stored.deleted_blobs {
        connection
            .prepare_cached(
                "UPDATE files SET state = ?1, content = NULL WHERE id = ?2 AND state <> ?1",
            )?
            .execute(params![TO_DELETE, blob])?;
    }
    for blob in &stored.blobs {
        connection
            .prepare_cached(
                "INSERT INTO files (state, key, id) VALUES (?, 0, ?) ON CONFLICT DO NOTHING",
            )?
            .execute(params![SYNCED, blob])?;
    }
    Ok(())
}

/// Brings together what two devices did at the same time, after everything has arrived.
fn settle(connection: &Connection) -> StoreResult<()> {
    let missing: i64 =
        connection.query_row("SELECT count(*) FROM records WHERE rev = 0", [], |row| {
            row.get(0)
        })?;
    if missing > 0 {
        // Deleting what refers to them would let the server delete records.
        return Err(DomainError::business_rule(
            "The server did not send all records. Nothing here was changed.",
            "RECORDS_MISSING",
        )
        .into());
    }
    release_deleted(connection)?;
    merge_statements(connection)
}

/// One device deleted a record while another used it.
fn release_deleted(connection: &Connection) -> StoreResult<()> {
    let mut named: Vec<Uuid> = Vec::new();
    let categories: Vec<Category> = records::all(connection, NOBODY)?;
    named.extend(categories.iter().filter_map(|category| category.parent_id));
    let imports: Vec<TransactionImport> = records::all(connection, NOBODY)?;
    named.extend(imports.iter().map(|import| import.account_id));
    let rules: Vec<Rule> = records::all(connection, NOBODY)?;
    named.extend(rules.iter().map(|rule| rule.group_id));
    for stored in records::all::<StoredStatement>(connection, NOBODY)? {
        named.push(stored.statement.account_id);
        named.extend(stored.statement.import_id);
    }
    named.sort_unstable();
    let mut query = connection.prepare_cached(
        "SELECT no, kind, id, EXISTS (SELECT 1 FROM transactions WHERE source = records.no)
           OR EXISTS (SELECT 1 FROM transactions WHERE destination = records.no)
           OR EXISTS (SELECT 1 FROM transactions WHERE category = records.no)
           OR EXISTS (SELECT 1 FROM transactions WHERE subcategory = records.no)
           OR EXISTS (SELECT 1 FROM transactions WHERE import = records.no)
           OR EXISTS (SELECT 1 FROM transaction_tags WHERE tag = records.no)
         FROM records WHERE live = 0 AND kind IN (1, 2, 3, 4, 6)",
    )?;
    let deleted = query.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    let deleted: Vec<(i64, i64, Uuid, bool)> = deleted.collect::<Result<_, _>>()?;
    for (no, kind, id, is_used) in deleted {
        if let Some(kind) = Kind::from_number(kind)
            && (is_used || named.binary_search(&id).is_ok())
        {
            records::release(connection, kind, no, id)?;
        }
    }
    Ok(())
}

/// Two devices read the statement of the same period. The first one stays.
fn merge_statements(connection: &Connection) -> StoreResult<()> {
    let mut statements: Vec<StoredStatement> = records::all(connection, NOBODY)?;
    let period = |stored: &StoredStatement| {
        let statement = &stored.statement;
        (statement.account_id, statement.period.to_string())
    };
    statements.sort_by_key(|stored| (period(stored), stored.id()));
    for pair in statements.windows(2) {
        let [first, second] = pair else { continue };
        if period(first) == period(second) {
            if let Some(import) = second.statement.import_id
                && first.statement.import_id != Some(import)
            {
                records::delete(connection, Kind::Import, import)?;
            }
            records::delete(connection, Kind::Statement, second.id())?;
        }
    }
    Ok(())
}

fn file_tasks(connection: &Connection, kid: &str) -> StoreResult<Vec<(i64, Uuid)>> {
    let key = key_number(connection, kid)?;
    let has_old_key: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM keys WHERE no <> ?)",
        [key],
        |row| row.get(0),
    )?;
    // The key of a file shows only when it is fetched. While there was one key, it has that.
    let mut query = connection.prepare_cached(
        "SELECT state, id FROM files WHERE state <> ?1 OR (?2 AND key <> ?3) ORDER BY id",
    )?;
    let tasks = query.query_map(params![SYNCED, has_old_key, key], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    Ok(tasks.collect::<Result<_, _>>()?)
}

impl Store {
    pub async fn standing(&self, kid: &str) -> DomainResult<Standing> {
        let kid = kid.to_owned();
        self.write_quietly("store.sync.standing.failed", move |connection| {
            let count = |condition: &str| -> StoreResult<u64> {
                let sql = format!("SELECT count(*) FROM records WHERE {condition}");
                let count: i64 = connection
                    .prepare_cached(&sql)?
                    .query_row([], |row| row.get(0))?;
                Ok(count.unsigned_abs())
            };
            let files = file_tasks(connection, &kid)?.len() as u64;
            Ok(Standing {
                version: meta(connection, VERSION)?.unwrap_or(0),
                is_complete: meta(connection, COMPLETE)?.unwrap_or(false),
                waiting: count("dirty > 0")? + files,
                changed: count("dirty > 0 AND dirty = 2")?,
            })
        })
        .await
    }

    pub async fn task(&self) -> DomainResult<Option<Task>> {
        self.read("store.sync.task.failed", |connection| {
            let task: Option<String> = meta(connection, TASK)?;
            Ok(task.as_deref().map(serde_json::from_str).transpose()?)
        })
        .await
    }

    pub async fn set_task(&self, task: Option<Task>) -> DomainResult<()> {
        self.write_quietly("store.sync.task.failed", move |connection| {
            match task {
                Some(task) => set_meta(connection, TASK, serde_json::to_string(&task)?)?,
                None => {
                    connection.execute("DELETE FROM meta WHERE name = ?", [TASK])?;
                }
            }
            Ok(())
        })
        .await
    }

    /// Starts over from nothing, with [`Task::Start`]. The server's next version comes after `version`.
    pub async fn clear(&self, version: i64) -> DomainResult<()> {
        self.write_quietly("store.sync.clear.failed", move |connection| {
            connection.execute_batch(
                "DELETE FROM records;
                 DELETE FROM keys;
                 DELETE FROM meta;
                 DELETE FROM transactions;
                 DELETE FROM transaction_tags;
                 DELETE FROM files;
                 DELETE FROM jobs;
                 INSERT INTO words (words) VALUES ('delete-all');",
            )?;
            set_meta(connection, TASK, serde_json::to_string(&Task::Start)?)?;
            set_meta(connection, VERSION, version)
        })
        .await
    }

    /// The server has fewer changes than before, for example after a restore. Everything is read
    /// again, and what the server lost goes back to it.
    pub async fn rewind(&self) -> DomainResult<()> {
        self.write_quietly("store.sync.rewind.failed", |connection| {
            connection.execute_batch(
                "UPDATE records SET version = 0, dirty = max(dirty, 1);
                 UPDATE files SET state = 1 WHERE state = 0 AND content IS NOT NULL;",
            )?;
            set_meta(connection, VERSION, 0)
        })
        .await
    }

    /// What was kept under a name, such as the answer to "who am I".
    pub async fn note(&self, name: &'static str) -> DomainResult<Option<String>> {
        self.read("store.sync.note.failed", move |connection| {
            meta(connection, name)
        })
        .await
    }

    pub async fn set_note(&self, name: &'static str, value: String) -> DomainResult<()> {
        self.write_quietly("store.sync.note.failed", move |connection| {
            set_meta(connection, name, value)
        })
        .await
    }

    /// The records are all here, and the server has none of them yet.
    pub async fn set_complete(&self) -> DomainResult<()> {
        self.write_quietly("store.sync.complete.failed", |connection| {
            set_meta(connection, COMPLETE, true)
        })
        .await
    }

    pub async fn pending(&self, limit: usize) -> DomainResult<Vec<Outgoing>> {
        self.read("store.sync.pending.failed", move |connection| {
            pending(connection, limit)
        })
        .await
    }

    pub async fn sent(
        &self,
        kid: &str,
        records: Vec<(i64, i64)>,
        versions: Vec<Option<i64>>,
    ) -> DomainResult<()> {
        let kid = kid.to_owned();
        self.write_quietly("store.sync.sent.failed", move |connection| {
            sent(connection, &kid, &records, &versions)
        })
        .await
    }

    /// Takes the records of a page, and settles after the last one.
    pub async fn receive(
        &self,
        kid: &str,
        records: Vec<Incoming>,
        last: Option<i64>,
    ) -> DomainResult<()> {
        let kid = kid.to_owned();
        self.write_quietly("store.sync.receive.failed", move |connection| {
            receive(connection, &kid, &records)?;
            let is_complete: bool = meta(connection, COMPLETE)?.unwrap_or(false);
            let Some(last) = last else {
                return Ok(());
            };
            if !(records.is_empty() && is_complete) {
                settle(connection)?;
                set_meta(connection, COMPLETE, true)?;
            }
            let version: i64 = meta(connection, VERSION)?.unwrap_or(0);
            set_meta(connection, VERSION, version.max(last))
        })
        .await
    }

    /// The files to send or delete. `is_upload` keeps to one kind: a file is there before the
    /// record that names it, and goes after it.
    pub async fn file_task(&self, kid: &str, is_upload: bool) -> DomainResult<Option<FileTask>> {
        let kid = kid.to_owned();
        self.write_quietly("store.sync.files.failed", move |connection| {
            let tasks = file_tasks(connection, &kid)?;
            let next = tasks
                .into_iter()
                .find(|(state, _)| (*state == TO_DELETE) != is_upload);
            let Some((state, id)) = next else {
                return Ok(None);
            };
            Ok(Some(match state {
                TO_UPLOAD => {
                    let content = connection
                        .prepare_cached("SELECT content FROM files WHERE id = ?")?
                        .query_row([id], |row| row.get(0))?;
                    FileTask::Upload(id, content)
                }
                TO_DELETE => FileTask::Delete(id),
                _ => FileTask::Check(id),
            }))
        })
        .await
    }

    /// The server has the file sealed with this key now.
    pub async fn file_sent(&self, kid: &str, id: Uuid) -> DomainResult<()> {
        let kid = kid.to_owned();
        self.write_quietly("store.sync.files.failed", move |connection| {
            let key = key_number(connection, &kid)?;
            connection
                .prepare_cached("UPDATE files SET state = ?, key = ? WHERE id = ? AND state <> ?")?
                .execute(params![SYNCED, key, id, TO_DELETE])?;
            Ok(())
        })
        .await
    }

    pub async fn file_deleted(&self, id: Uuid) -> DomainResult<()> {
        self.write_quietly("store.sync.files.failed", move |connection| {
            connection
                .prepare_cached("DELETE FROM files WHERE id = ? AND state = ?")?
                .execute(params![id, TO_DELETE])?;
            Ok(())
        })
        .await
    }

    /// The key was replaced: what the server has under another one is sent again.
    pub async fn use_key(&self, kid: &str) -> DomainResult<()> {
        let kid = kid.to_owned();
        self.write_quietly("store.sync.key.failed", move |connection| {
            let key = key_number(connection, &kid)?;
            connection.execute(
                "UPDATE records SET dirty = 1 WHERE dirty = 0 AND key <> ? AND version > 0",
                [key],
            )?;
            Ok(())
        })
        .await
    }
}
