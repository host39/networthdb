//! Copies the data of the Node version (branch `v1`) into this one. See `docs/import.md`. It goes
//! away once that data is moved.

mod crypto;
mod source;
mod target;
mod vault;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;
use networthdb_core::{BoxError, SecretBox, UserId};
use networthdb_database::DbPool;
use rsauth::{Invitee, Page, Principal, Role, RsAuth, SessionId, Username};
use sqlx::postgres::PgConnectOptions;

pub use crate::crypto::OldKey;
use crate::source::{OldUser, Source};
use crate::target::{Target, import_ids};
use crate::vault::Vault;

/// Who invites the imported accounts, in the logs.
const ACTOR: &str = "import";

pub struct SourceConfig {
    pub database: PgConnectOptions,
    /// Without it the statement files stay behind.
    pub filestore: Option<PathBuf>,
    /// Needed when the Node version encrypted its data.
    pub key: Option<OldKey>,
}

pub struct Destination {
    pub pool: DbPool,
    pub auth: RsAuth,
    pub secrets: Arc<dyn SecretBox>,
    /// Replaces the data of accounts that already have some.
    pub replace: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Counts {
    pub accounts: usize,
    pub categories: usize,
    pub tags: usize,
    pub transactions: usize,
    pub rules: usize,
    pub statements: usize,
    pub files: usize,
}

#[derive(Default)]
pub struct UserReport {
    pub username: String,
    /// With which the person sets their password, when the account is new.
    pub enrollment: Option<String>,
    pub counts: Counts,
    /// What was not carried over.
    pub notes: Vec<String>,
    /// Where this version reads something else than the source holds.
    pub differences: Vec<String>,
}

/// Imports every user, and compares each with the source.
pub async fn run(source: SourceConfig, to: &Destination) -> Result<Vec<UserReport>, BoxError> {
    let mut connection = source::connect(source.database).await?;
    let mut old = Source::open(&mut connection, source.key).await?;
    let target = Target::new(&to.pool, to.secrets.clone());
    let users = old.users().await?;
    let known = accounts(&to.auth).await?;
    // Nothing is written before every user passes these checks.
    for user in &users {
        old.data_key(user)?;
        let Some(owner) = known.get(&user.username.to_lowercase()) else {
            continue;
        };
        if !to.replace && target.has_data(*owner).await? {
            return Err(format!(
                "{} already has data here. Nothing was imported. Run it with --replace to delete that data and import again.",
                user.username
            )
            .into());
        }
    }

    let mut reports = Vec::with_capacity(users.len());
    for user in &users {
        let mut report = UserReport {
            username: user.username.clone(),
            ..UserReport::default()
        };
        let owner = match known.get(&user.username.to_lowercase()) {
            Some(owner) => *owner,
            None => invite(&to.auth, user, &mut report).await?,
        };
        let filestore = source.filestore.as_deref();
        let done = copy(&mut old, &target, filestore, user, owner, &mut report).await;
        // The report still goes out: it holds the only copy of the enrollment token.
        if let Err(error) = done {
            report
                .differences
                .push(format!("the import of this user stopped: {error}"));
        }
        reports.push(report);
    }
    Ok(reports)
}

async fn copy(
    old: &mut Source<'_>,
    target: &Target,
    filestore: Option<&Path>,
    user: &OldUser,
    owner: UserId,
    report: &mut UserReport,
) -> Result<(), BoxError> {
    let key = old.data_key(user)?;
    let notes = &mut report.notes;
    let books = old.books(user, owner, key.as_ref(), notes).await?;
    target.clear(owner).await?;
    target.write(owner, &books).await?;
    report.counts = Counts {
        accounts: books.accounts.len(),
        categories: books.categories.len(),
        tags: books.tags.len(),
        transactions: books.transactions.len(),
        rules: books.rules.len(),
        ..Counts::default()
    };
    report.differences = target.differences(owner, &books).await?;
    if let Some(filestore) = filestore {
        let vault = Vault::open(filestore, user.id, key)?;
        let written = statements(target, vault, &books, notes).await?;
        (report.counts.statements, report.counts.files) = written;
        if target.statement_counts(owner, &books.accounts).await? != written {
            report
                .differences
                .push("statements differ from the source".to_owned());
        }
    }
    Ok(())
}

async fn statements(
    target: &Target,
    mut vault: Vault,
    books: &source::Books,
    notes: &mut Vec<String>,
) -> Result<(usize, usize), BoxError> {
    let imports = import_ids(books);
    let now = Timestamp::now();
    let mut counts = (0, 0);
    for account in &books.accounts {
        for mut old in vault.statements(account, now, notes)? {
            // The Node version kept the id of an import that was deleted since.
            old.statement.import_id = old.statement.import_id.filter(|id| imports.contains(id));
            target.write_statement(&old).await?;
            counts.0 += 1;
            counts.1 += old.files.len();
        }
    }
    notes.extend(
        vault
            .unread()
            .map(|file| format!("file {file} belongs to no statement and was left out")),
    );
    Ok(counts)
}

/// The accounts of this version by lowercase username.
async fn accounts(auth: &RsAuth) -> Result<HashMap<String, UserId>, BoxError> {
    let actor = actor()?;
    let mut found = HashMap::new();
    loop {
        let page = Page::new(found.len() as u64, Page::MAX_LIMIT);
        let (users, _) = auth.admin().list(&actor, page).await?;
        if users.is_empty() {
            return Ok(found);
        }
        for user in users {
            found.insert(user.username.canonical(), UserId::new(user.id.as_uuid()));
        }
    }
}

async fn invite(
    auth: &RsAuth,
    user: &OldUser,
    report: &mut UserReport,
) -> Result<UserId, BoxError> {
    let name = user.display_name().unwrap_or_else(|| {
        let note = "the display name is missing or sealed by the browser: the username stands in";
        report.notes.push(note.to_owned());
        &user.username
    });
    let invitee = Invitee::new(&user.username, name, user.role.parse()?)?;
    let enrollment = auth.admin().invite(&actor()?, invitee).await?;
    report.enrollment = Some(enrollment.token.expose().to_owned());
    Ok(UserId::new(enrollment.user.id.as_uuid()))
}

fn actor() -> Result<Principal, BoxError> {
    Ok(Principal::new(
        rsauth::UserId::generate(),
        Username::new(ACTOR)?,
        Role::Administrator,
        SessionId::generate(),
    ))
}

/// The path of the filestore, which must exist: a typing mistake must not leave files behind.
pub fn filestore(path: &str) -> Result<PathBuf, BoxError> {
    if Path::new(path).is_dir() {
        Ok(PathBuf::from(path))
    } else {
        Err("SOURCE_FILESTORE is not a folder.".into())
    }
}
