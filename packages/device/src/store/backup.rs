use async_trait::async_trait;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::backup::books::{Books, damaged};
use networthdb_core::domains::backup::repositories::{BackupRepository, Restoration};
use networthdb_core::domains::statements::entities::{FileFormat, Statement};
use networthdb_core::{DomainError, DomainResult, UserId};
use rusqlite::Connection;
use tokio::sync::OwnedMutexGuard;
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::{StoreError, StoreResult};
use crate::store::records::{self, Kind, Numbers};
use crate::store::statements::{self, StoredStatement, TO_DELETE};
use crate::store::{ledger, rules, settings, taxonomy};

const REPLACE: &str = "store.backup.replace.failed";

struct StoreRestoration {
    /// `None` once it is committed.
    writer: Option<OwnedMutexGuard<Connection>>,
    store: Store,
}

#[async_trait]
impl BackupRepository for Store {
    async fn read(&self, user: UserId) -> DomainResult<Books> {
        let read = move |connection: &Connection| {
            let mut categories = records::all(connection, user)?;
            sort_parents(&mut categories);
            let statements: Vec<StoredStatement> = records::all(connection, user)?;
            Ok(Books {
                accounts: records::all(connection, user)?,
                categories,
                tags: records::all(connection, user)?,
                rule_groups: records::all(connection, user)?,
                rules: records::all(connection, user)?,
                imports: records::all(connection, user)?,
                transactions: ledger::all(connection, user)?,
                statements: statements
                    .into_iter()
                    .map(|stored| stored.statement)
                    .collect(),
                settings: settings::get(connection)?,
            })
        };
        Self::read(self, "store.backup.read.failed", read).await
    }

    async fn has_records(&self, user: UserId) -> DomainResult<bool> {
        let read = move |connection: &Connection| {
            let accounts: Vec<Account> = records::all(connection, user)?;
            let others: i64 = connection.query_row(
                "SELECT count(*) FROM records WHERE live = 1 AND kind IN (?, ?, ?)",
                [Kind::Category, Kind::Tag, Kind::RuleGroup].map(|kind| kind as i64),
                |row| row.get(0),
            )?;
            let is_own = |account: &Account| account.account_type.is_instrument();
            Ok(others > 0 || accounts.iter().any(is_own))
        };
        Self::read(self, "store.backup.read.failed", read).await
    }

    async fn replace(&self, _: UserId, books: &Books) -> DomainResult<Box<dyn Restoration>> {
        // From here on, dropping it undoes what was done.
        let mut restoration = StoreRestoration {
            writer: Some(self.lock().await),
            store: self.clone(),
        };
        let books = books.clone();
        restoration
            .run(move |connection| {
                connection.execute_batch("BEGIN IMMEDIATE")?;
                replace(connection, &books)
            })
            .await?;
        Ok(Box::new(restoration))
    }
}

/// Children come after their parents.
fn sort_parents(categories: &mut [networthdb_core::domains::taxonomy::entities::Category]) {
    categories.sort_by_key(|category| category.parent_id.is_some());
}

fn replace(connection: &Connection, books: &Books) -> StoreResult<()> {
    // The mail sources are not in a backup and stay.
    connection.execute(
        "UPDATE records SET rev = rev + 1, live = 0, dirty = 2, value = NULL
         WHERE live = 1 AND kind <> ?",
        [Kind::MailSource as i64],
    )?;
    connection.execute("UPDATE files SET state = ?, content = NULL", [TO_DELETE])?;
    connection.execute_batch(
        "DELETE FROM transactions;
         DELETE FROM transaction_tags;
         DELETE FROM jobs;
         DELETE FROM statement_mail;
         INSERT INTO words (words) VALUES ('delete-all');",
    )?;
    for account in &books.accounts {
        records::put(connection, account)?;
    }
    for category in &books.categories {
        taxonomy::insert_category(connection, category)?;
    }
    for tag in &books.tags {
        taxonomy::insert_tag(connection, tag)?;
    }
    for group in &books.rule_groups {
        records::put(connection, group)?;
    }
    for rule in &books.rules {
        rules::insert_rule(connection, rule)?;
    }
    for import in &books.imports {
        ledger::insert_import(connection, import)?;
    }
    let mut numbers = Numbers::strict(connection);
    for transaction in &books.transactions {
        ledger::insert(&mut numbers, transaction)?;
    }
    for statement in &books.statements {
        numbers.get_some(Kind::Import, statement.import_id)?;
        statements::put(connection, &StoredStatement::new(statement.clone()))?;
    }
    if let Some(settings) = &books.settings {
        settings::put(connection, settings)?;
    }
    Ok(())
}

impl StoreRestoration {
    async fn run(
        &mut self,
        work: impl FnOnce(&Connection) -> StoreResult<()> + Send + 'static,
    ) -> DomainResult<()> {
        let failed = |error| DomainError::internal(REPLACE, error);
        let writer = self.writer.take();
        let writer = writer.ok_or_else(|| DomainError::internal(REPLACE, "already committed"))?;
        let task = move || {
            let result = work(&writer);
            (writer, result)
        };
        let (writer, result) = tokio::task::spawn_blocking(task).await.map_err(failed)?;
        self.writer = Some(writer);
        // The records came from a file, so what does not fit together is its fault.
        result.map_err(|error| match error {
            StoreError::Domain(_) => damaged(),
            error => error.domain(REPLACE),
        })
    }
}

impl Drop for StoreRestoration {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take()
            && let Err(error) = writer.execute_batch("ROLLBACK")
        {
            tracing::warn!(error = %error, "store.backup.rollback.failed");
        }
    }
}

#[async_trait]
impl Restoration for StoreRestoration {
    async fn add_file(
        &mut self,
        statement: &Statement,
        format: FileFormat,
        content: &[u8],
    ) -> DomainResult<()> {
        let (user, id): (UserId, Uuid) = (statement.user_id, statement.id);
        let content = content.to_vec();
        self.run(move |connection| {
            let stored: Option<StoredStatement> = records::get(connection, user, id)?;
            let blob = stored.and_then(|stored| stored.blob(format));
            statements::insert_file(connection, blob.ok_or_else(damaged)?, &content)
        })
        .await
    }

    async fn commit(mut self: Box<Self>) -> DomainResult<()> {
        self.run(|connection| Ok(connection.execute_batch("COMMIT")?))
            .await?;
        self.writer = None;
        self.store.changed.notify_one();
        Ok(())
    }
}
