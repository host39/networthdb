use async_trait::async_trait;
use jiff::Timestamp;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::statements::entities::{FileFormat, Statement, StatementFileInfo};
use networthdb_core::domains::statements::repositories::{StatementChange, StatementRepository};
use networthdb_core::{DomainResult, UserId};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::{StoreResult, stale};
use crate::store::ledger;
use crate::store::records::{self, Entity, Kind};

/// Where a file of `files` stands.
pub const SYNCED: i64 = 0;
pub const TO_UPLOAD: i64 = 1;
pub const TO_DELETE: i64 = 2;

/// Brings the files that the server has and this device does not.
#[async_trait]
pub trait FileSource: Send + Sync {
    async fn fetch(&self, id: Uuid) -> DomainResult<Vec<u8>>;
}

/// A statement and the ids of its files, which say nothing to the server.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoredStatement {
    #[serde(flatten)]
    pub statement: Statement,
    /// In the order of `statement.files`.
    pub blobs: Vec<Uuid>,
}

impl Entity for StoredStatement {
    const KIND: Kind = Kind::Statement;

    fn id(&self) -> Uuid {
        self.statement.id
    }

    fn created_at(&self) -> Timestamp {
        self.statement.created_at
    }

    fn set_owner(&mut self, user: UserId) {
        self.statement.user_id = user;
    }
}

impl StoredStatement {
    pub fn new(statement: Statement) -> Self {
        Self {
            blobs: statement.files.iter().map(|_| Uuid::new_v4()).collect(),
            statement,
        }
    }

    /// Takes the files that only `other`, the same statement on another device, has. Says whether
    /// there were any.
    pub fn add_files_of(&mut self, other: &Self) -> bool {
        let count = self.blobs.len();
        for (file, blob) in other.statement.files.iter().zip(&other.blobs) {
            if self.blob(file.format).is_none() {
                self.statement.files.push(*file);
                self.blobs.push(*blob);
            }
        }
        self.blobs.len() > count
    }

    pub fn blob(&self, format: FileFormat) -> Option<Uuid> {
        let files = self.statement.files.iter().zip(&self.blobs);
        files
            .filter(|(file, _)| file.format == format)
            .map(|(_, blob)| *blob)
            .next()
    }
}

/// Refuses a second statement for the same period.
pub fn put(connection: &Connection, stored: &StoredStatement) -> StoreResult<()> {
    let statement = &stored.statement;
    records::find(connection, Kind::Account, statement.account_id)?.ok_or_else(stale)?;
    let known: Vec<StoredStatement> = records::all(connection, statement.user_id)?;
    let is_same = |known: &StoredStatement| {
        known.statement.id != statement.id
            && known.statement.account_id == statement.account_id
            && known.statement.period == statement.period
    };
    if known.iter().any(is_same) {
        return Err(StatementFileInfo::exists().into());
    }
    records::put(connection, stored)?;
    Ok(())
}

pub fn insert_file(connection: &Connection, id: Uuid, content: &[u8]) -> StoreResult<()> {
    connection
        .prepare_cached("INSERT INTO files (state, key, id, content) VALUES (?, 0, ?, ?)")?
        .execute(params![TO_UPLOAD, id, content])?;
    Ok(())
}

/// Marks the files of a statement for deletion.
pub fn drop_files(connection: &Connection, statement: Uuid) -> StoreResult<()> {
    let nobody = UserId::new(Uuid::nil());
    let stored: Option<StoredStatement> = records::get(connection, nobody, statement)?;
    for blob in stored.into_iter().flat_map(|stored| stored.blobs) {
        connection
            .prepare_cached(
                "INSERT INTO files (state, key, id) VALUES (?1, 0, ?2)
                 ON CONFLICT DO UPDATE SET state = ?1, content = NULL",
            )?
            .execute(params![TO_DELETE, blob])?;
    }
    Ok(())
}

fn add_file(
    connection: &Connection,
    statement: &Statement,
    format: FileFormat,
    content: &[u8],
) -> StoreResult<()> {
    let known: Option<StoredStatement> = records::get(connection, statement.user_id, statement.id)?;
    let mut stored = match known {
        // A new file can say more about a statement that is there.
        Some(known) => StoredStatement {
            statement: Statement {
                opening_balance: statement.opening_balance,
                closing_balance: statement.closing_balance,
                range: statement.range,
                approximate: statement.approximate,
                annual_months: statement.annual_months.clone(),
                ..known.statement
            },
            blobs: known.blobs,
        },
        None => StoredStatement {
            statement: Statement {
                files: Vec::new(),
                ..statement.clone()
            },
            blobs: Vec::new(),
        },
    };
    if stored.blob(format).is_some() {
        return Err(StatementFileInfo::exists().into());
    }
    let id = Uuid::new_v4();
    stored.statement.files.push(StatementFileInfo {
        format,
        size: content.len() as u64,
    });
    stored.blobs.push(id);
    put(connection, &stored)?;
    insert_file(connection, id, content)
}

#[async_trait]
impl StatementRepository for Store {
    async fn list(&self, user: UserId, account: Uuid) -> DomainResult<Vec<Statement>> {
        self.read("store.statements.list.failed", move |connection| {
            list(connection, user, account)
        })
        .await
    }

    async fn apply(&self, account: &Account, change: StatementChange) -> DomainResult<()> {
        let (user, account_id, updated_at) = (account.user_id, account.id, account.updated_at);
        self.write("store.statements.apply.failed", move |connection| {
            let current: Account = records::get(connection, user, account_id)?.ok_or_else(stale)?;
            if current.updated_at != updated_at
                || list(connection, user, account_id)? != change.before
            {
                return Err(stale());
            }
            for file in change.files {
                add_file(connection, &file.statement, file.format, &file.content)?;
            }
            for statement in change.coverage {
                let mut stored: StoredStatement =
                    records::get(connection, user, statement.id)?.ok_or_else(stale)?;
                stored.statement.range = statement.range;
                stored.statement.approximate = statement.approximate;
                stored.statement.annual_months = statement.annual_months;
                records::put(connection, &stored)?;
            }
            for change in &change.ledger {
                ledger::apply(connection, user, change)?;
            }
            if let Some(id) = change.remove {
                records::delete(connection, Kind::Statement, id)?;
            }
            Ok(())
        })
        .await
    }

    async fn add_file(
        &self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()> {
        let (statement, content) = (statement.clone(), content.to_vec());
        self.write("store.statements.add-file.failed", move |connection| {
            add_file(connection, &statement, format, &content)
        })
        .await
    }

    async fn file(
        &self,
        user: UserId,
        statement: Uuid,
        format: FileFormat,
    ) -> DomainResult<Option<Vec<u8>>> {
        let key = "store.statements.file.failed";
        let find = move |connection: &Connection| {
            let stored: Option<StoredStatement> = records::get(connection, user, statement)?;
            let Some(id) = stored.and_then(|stored| stored.blob(format)) else {
                return Ok(None);
            };
            let content: Option<Option<Vec<u8>>> = connection
                .prepare_cached("SELECT content FROM files WHERE id = ?")?
                .query_row([id], |row| row.get(0))
                .optional()?;
            Ok(Some((id, content.flatten())))
        };
        let (id, content) = match self.read(key, find).await? {
            None => return Ok(None),
            Some((id, content)) => (id, content),
        };
        if content.is_some() {
            return Ok(content);
        }
        let Some(source) = self.source.get() else {
            return Ok(None);
        };
        let content = source.fetch(id).await?;
        let copy = content.clone();
        self.write_quietly(key, move |connection| {
            connection
                .prepare_cached("UPDATE files SET content = ? WHERE id = ? AND state = ?")?
                .execute(params![copy, id, SYNCED])?;
            Ok(())
        })
        .await?;
        Ok(Some(content))
    }
}

fn list(connection: &Connection, user: UserId, account: Uuid) -> StoreResult<Vec<Statement>> {
    let stored: Vec<StoredStatement> = records::all(connection, user)?;
    let mut statements: Vec<Statement> = stored
        .into_iter()
        .map(|stored| stored.statement)
        .filter(|statement| statement.account_id == account)
        .collect();
    for statement in &mut statements {
        statement.files.sort_by_key(|file| file.format.as_str());
    }
    statements.sort_by_key(|statement| (statement.range.from, statement.period.to_string()));
    Ok(statements)
}
