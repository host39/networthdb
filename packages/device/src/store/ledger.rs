use std::collections::HashMap;

use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::ledger::repositories::{
    AccountTotals, LedgerChange, LedgerRepository, TransactionFilter,
};
use networthdb_core::{DomainResult, PaginatedResult, PaginationOptions, UserId};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::{StoreResult, stale};
use crate::store::records::{self, Ids, Kind, Numbers};
use crate::store::statements::StoredStatement;

const COLUMNS: &str = "transactions.no, date, amount, source, destination, category, subcategory,
  import, created, updated, description, ref_no,
  (SELECT group_concat(tag) FROM transaction_tags WHERE transaction_no = transactions.no)";
const ORDER: &str = " ORDER BY date DESC, created DESC, no DESC";
/// The text index knows pieces of this many characters.
const PIECE: usize = 3;
/// Stands after each description in the index, so that a piece begins with its last characters too.
const END: &str = "\u{1}\u{1}";
/// More matches than this are found faster from the newest transaction down than from the index.
const COMMON: u64 = 20_000;
/// Counting stops here, since nobody turns that many pages and counting on takes longer than all
/// the rest. The web app shows this total as "more than 50,000".
const MOST: u64 = 50_001;
/// A word of one or two characters stands for at most this many pieces that begin with it.
const MOST_PIECES: usize = 400;

pub fn date_number(date: Date) -> i64 {
    i64::from(date.year()) * 10_000 + i64::from(date.month()) * 100 + i64::from(date.day())
}

pub fn number_date(number: i64) -> StoreResult<Date> {
    let part = |value: i64| i8::try_from(value).ok();
    let date = i16::try_from(number / 10_000)
        .ok()
        .zip(part(number / 100 % 100).zip(part(number % 100)))
        .and_then(|(year, (month, day))| Date::new(year, month, day).ok());
    Ok(date.ok_or(rusqlite::Error::IntegralValueOutOfRange(1, number))?)
}

fn timestamp(microseconds: i64) -> StoreResult<Timestamp> {
    let outside = |_| rusqlite::Error::IntegralValueOutOfRange(8, microseconds);
    Ok(Timestamp::from_microsecond(microseconds).map_err(outside)?)
}

/// What a filter asks for, as SQL.
struct Conditions {
    /// One query each, whose results have nothing in common.
    parts: Vec<Query>,
    word: Option<String>,
    /// The word as a question to the text index, if it can answer it.
    pieces: Option<String>,
    has_more_than_word: bool,
}

#[derive(Clone, Default)]
struct Query {
    sql: String,
    values: Vec<Value>,
}

impl Query {
    fn push(&mut self, sql: &str, values: impl IntoIterator<Item = Value>) {
        self.sql.push_str(if self.sql.is_empty() {
            " WHERE "
        } else {
            " AND "
        });
        self.sql.push_str(sql);
        self.values.extend(values);
    }
}

impl Conditions {
    fn new(connection: &Connection, user: UserId, filter: &TransactionFilter) -> StoreResult<Self> {
        // Nothing has the number of a record that is not there.
        let number = |kind, id| -> StoreResult<Value> {
            Ok(Value::Integer(
                records::find(connection, kind, id)?.unwrap_or(-1),
            ))
        };
        let mut query = Query::default();
        if let Some(id) = filter.counterpart_account_id {
            let account = number(Kind::Account, id)?;
            query.push(
                "(source = ? OR destination = ?)",
                [account.clone(), account],
            );
        }
        if filter.uncategorized_spend {
            let accounts: Vec<Account> = records::all(connection, user)?;
            let numbers = |is_wanted: fn(&Account) -> bool| -> StoreResult<String> {
                let mut numbers = Vec::new();
                for account in accounts.iter().filter(|account| is_wanted(account)) {
                    numbers.extend(records::find(connection, Kind::Account, account.id)?);
                }
                let numbers: Vec<_> = numbers.iter().map(ToString::to_string).collect();
                Ok(numbers.join(","))
            };
            let from = numbers(|account| account.account_type.is_instrument())?;
            let to = numbers(|account| account.account_type.takes_spending())?;
            query.push(
                // The signs keep SQLite from the indexes of the accounts, which have too many rows.
                &format!("category IS NULL AND +source IN ({from}) AND +destination IN ({to})"),
                [],
            );
        }
        if let Some(range) = filter.range {
            query.push(
                "date BETWEEN ? AND ?",
                [range.from, range.to].map(|date| Value::Integer(date_number(date))),
            );
        }
        for (column, kind, id) in [
            ("category = ?", Kind::Category, filter.category_id),
            ("subcategory = ?", Kind::Category, filter.subcategory_id),
            ("source = ?", Kind::Account, filter.source_account_id),
            (
                "destination = ?",
                Kind::Account,
                filter.destination_account_id,
            ),
            (
                "no IN (SELECT transaction_no FROM transaction_tags WHERE tag = ?)",
                Kind::Tag,
                filter.tag_id,
            ),
        ] {
            if let Some(id) = id {
                query.push(column, [number(kind, id)?]);
            }
        }
        for (column, amount) in [
            ("amount >= ?", filter.amount_min),
            ("amount <= ?", filter.amount_max),
        ] {
            if let Some(amount) = amount {
                query.push(column, [Value::Integer(amount)]);
            }
        }
        let has_more_than_word = filter.account_id.is_some() || !query.sql.is_empty();
        let parts = if let Some(id) = filter.account_id {
            // Each side has its index.
            let account = number(Kind::Account, id)?;
            ["source = ?", "destination = ?"]
                .map(|side| {
                    let mut query = query.clone();
                    query.push(side, [account.clone()]);
                    query
                })
                .into()
        } else {
            vec![query]
        };
        let word = filter.word.as_ref().map(|word| word.to_lowercase());
        let pieces = word.as_deref().map(|word| pieces(connection, word));
        Ok(Self {
            parts,
            pieces: pieces.transpose()?.flatten(),
            word,
            has_more_than_word,
        })
    }

    /// The parts, with the word looked up in the index if it has one.
    fn indexed(&self) -> Vec<Query> {
        match &self.pieces {
            Some(pieces) => self.with(
                "no IN (SELECT rowid FROM words WHERE words MATCH ?)",
                pieces.clone(),
            ),
            None => self.scanned(),
        }
    }

    /// The parts, with the word looked up in each description.
    fn scanned(&self) -> Vec<Query> {
        match &self.word {
            Some(word) if !word.is_empty() => {
                self.with("contains_lower(description, ?)", word.clone())
            }
            _ => self.parts.clone(),
        }
    }

    fn with(&self, sql: &str, value: String) -> Vec<Query> {
        let mut parts = self.parts.clone();
        for part in &mut parts {
            part.push(sql, [Value::Text(value.clone())]);
        }
        parts
    }

    /// How many transactions the index has for the word, at most [`MOST`], or `None` when it
    /// cannot say.
    fn matches(&self, connection: &Connection) -> StoreResult<Option<u64>> {
        let Some(pieces) = &self.pieces else {
            return Ok(None);
        };
        let count: i64 = connection
            .prepare_cached(
                "SELECT count(*) FROM (SELECT 1 FROM words WHERE words MATCH ? LIMIT ?)",
            )?
            .query_row(params![pieces, MOST as i64], |row| row.get(0))?;
        Ok(Some(count.unsigned_abs()))
    }
}

/// `word` as a question to the text index. A short one is in the index as the beginning of longer
/// pieces, and `None` when there are too many of them.
fn pieces(connection: &Connection, word: &str) -> StoreResult<Option<String>> {
    let phrase = |word: &str| format!("\"{}\"", word.replace('"', "\"\""));
    if word.chars().count() >= PIECE {
        return Ok(Some(phrase(word)));
    }
    let mut query = connection
        .prepare_cached("SELECT term FROM pieces WHERE term >= ?1 AND term < ?1 || ?2 LIMIT ?3")?;
    let limit = MOST_PIECES as i64 + 1;
    let terms = query.query_map(params![word, char::MAX.to_string(), limit], |row| {
        row.get::<_, String>(0)
    })?;
    let terms: Vec<_> = terms.collect::<Result<_, _>>()?;
    if terms.len() > MOST_PIECES {
        return Ok(None);
    }
    if terms.is_empty() {
        // Nothing has the word, and nothing has this either.
        return Ok(Some(phrase(&format!("{word}{}", char::MAX))));
    }
    let terms: Vec<_> = terms.iter().map(|term| phrase(term)).collect();
    Ok(Some(terms.join(" OR ")))
}

/// Counts to [`MOST`].
fn count(connection: &Connection, parts: &[Query]) -> StoreResult<u64> {
    let mut total = 0;
    for part in parts {
        let left = MOST - total;
        let sql = format!(
            "SELECT count(*) FROM (SELECT 1 FROM transactions{} LIMIT {left})",
            part.sql
        );
        let count: i64 = connection
            .prepare_cached(&sql)?
            .query_row(params_from_iter(&part.values), |row| row.get(0))?;
        total += count.unsigned_abs();
    }
    Ok(total)
}

fn list(
    connection: &Connection,
    user: UserId,
    filter: &TransactionFilter,
    page: Option<PaginationOptions>,
) -> StoreResult<PaginatedResult<Transaction>> {
    let conditions = Conditions::new(connection, user, filter)?;
    let Some(page) = page else {
        let mut items = Vec::new();
        for part in conditions.indexed() {
            let sql = format!("SELECT {COLUMNS} FROM transactions{}", part.sql);
            items.append(&mut select(connection, user, &sql, &part.values)?);
        }
        items.sort_by_key(|item| std::cmp::Reverse((item.values.date, item.created_at, item.id)));
        let total = items.len() as u64;
        return Ok(PaginatedResult { items, total });
    };
    let matches = conditions.matches(connection)?;
    let indexed = conditions.indexed();
    let total = match matches {
        Some(matches) if !conditions.has_more_than_word => matches,
        _ => 0,
    };
    let is_common = matches.is_some_and(|matches| matches > COMMON);
    let parts = if is_common {
        conditions.scanned()
    } else {
        indexed
    };
    let total = if total == 0 && matches != Some(0) {
        count(connection, &parts)?
    } else {
        total
    };
    // The newest of each part first, so that no part is read to its end.
    let end = page.offset.saturating_add(page.limit);
    let mut values = Vec::new();
    let mut selects = Vec::new();
    for part in parts {
        selects.push(format!(
            "SELECT * FROM (SELECT no, date, created FROM transactions{}{ORDER} LIMIT {end})",
            part.sql
        ));
        values.extend(part.values);
    }
    let sql = format!(
        "SELECT no FROM ({}){ORDER} LIMIT {} OFFSET {}",
        selects.join(" UNION ALL "),
        page.limit,
        page.offset
    );
    let mut query = connection.prepare_cached(&sql)?;
    let numbers = query.query_map(params_from_iter(&values), |row| row.get::<_, i64>(0))?;
    let sql = format!("SELECT {COLUMNS} FROM transactions WHERE no = ?");
    let mut items = Vec::new();
    for no in numbers {
        items.append(&mut select(connection, user, &sql, &[Value::Integer(no?)])?);
    }
    Ok(PaginatedResult { items, total })
}

fn select(
    connection: &Connection,
    user: UserId,
    sql: &str,
    values: &[Value],
) -> StoreResult<Vec<Transaction>> {
    let mut ids = Ids::new(connection);
    let mut query = connection.prepare_cached(sql)?;
    let mut rows = query.query(params_from_iter(values))?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        items.push(transaction(user, row, &mut ids)?);
    }
    Ok(items)
}

fn transaction(user: UserId, row: &Row<'_>, ids: &mut Ids<'_>) -> StoreResult<Transaction> {
    let mut tag_ids = Vec::new();
    if let Some(tags) = row.get::<_, Option<String>>(12)? {
        for tag in tags.split(',').filter_map(|tag| tag.parse().ok()) {
            tag_ids.push(ids.get(tag)?);
        }
        tag_ids.sort_unstable();
    }
    Ok(Transaction {
        id: ids.once(row.get(0)?)?,
        user_id: user,
        values: TransactionInput {
            date: number_date(row.get(1)?)?,
            amount: row.get(2)?,
            source_account_id: ids.get(row.get(3)?)?,
            destination_account_id: ids.get(row.get(4)?)?,
            category_id: ids.get_some(row.get(5)?)?,
            subcategory_id: ids.get_some(row.get(6)?)?,
            description: row.get(10)?,
            ref_no: row.get(11)?,
            tag_ids,
        },
        import_id: ids.get_some(row.get(7)?)?,
        created_at: timestamp(row.get(8)?)?,
        updated_at: timestamp(row.get(9)?)?,
    })
}

/// Every transaction, the oldest record first.
pub fn all(connection: &Connection, user: UserId) -> StoreResult<Vec<Transaction>> {
    let sql = format!("SELECT {COLUMNS} FROM transactions");
    let mut items = select(connection, user, &sql, &[])?;
    items.sort_by_key(|item| (item.created_at, item.id));
    Ok(items)
}

pub fn get(connection: &Connection, user: UserId, no: i64) -> StoreResult<Option<Transaction>> {
    let sql = format!("SELECT {COLUMNS} FROM transactions WHERE no = ?");
    Ok(select(connection, user, &sql, &[Value::Integer(no)])?.pop())
}

/// Writes the columns of a transaction that has the number `no`.
pub fn write(numbers: &mut Numbers<'_>, no: i64, item: &Transaction) -> StoreResult<()> {
    let connection = numbers.connection;
    let values = &item.values;
    let description = values.description.to_lowercase();
    let known: Option<String> = connection
        .prepare_cached("SELECT description FROM transactions WHERE no = ?")?
        .query_row([no], |row| row.get(0))
        .optional()?;
    connection
        .prepare_cached(
            "INSERT OR REPLACE INTO transactions (no, date, amount, source, destination, category,
               subcategory, import, created, updated, description, ref_no)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )?
        .execute(params![
            no,
            date_number(values.date),
            values.amount,
            numbers.get(Kind::Account, values.source_account_id)?,
            numbers.get(Kind::Account, values.destination_account_id)?,
            numbers.get_some(Kind::Category, values.category_id)?,
            numbers.get_some(Kind::Category, values.subcategory_id)?,
            numbers.get_some(Kind::Import, item.import_id)?,
            item.created_at.as_microsecond(),
            item.updated_at.as_microsecond(),
            values.description,
            values.ref_no,
        ])?;
    if known.is_none_or(|known| known.to_lowercase() != description) {
        connection
            .prepare_cached("INSERT OR REPLACE INTO words (rowid, description) VALUES (?, ?)")?
            .execute(params![no, format!("{description}{END}")])?;
    }
    connection
        .prepare_cached("DELETE FROM transaction_tags WHERE transaction_no = ?")?
        .execute([no])?;
    for tag in &values.tag_ids {
        connection
            .prepare_cached("INSERT INTO transaction_tags (transaction_no, tag) VALUES (?, ?)")?
            .execute([no, numbers.get(Kind::Tag, *tag)?])?;
    }
    Ok(())
}

pub fn insert(numbers: &mut Numbers<'_>, item: &Transaction) -> StoreResult<()> {
    let no = records::touch(numbers.connection, Kind::Transaction, item.id, None)?;
    write(numbers, no, item)
}

pub(super) fn apply(
    connection: &Connection,
    user: UserId,
    change: &LedgerChange,
) -> StoreResult<()> {
    if let Some(id) = change.synced_statement {
        // Two syncs at once would each add the transactions and remove only the old ones.
        let statement: Option<StoredStatement> = records::get(connection, user, id)?;
        if statement.map(|stored| stored.statement.import_id) != Some(change.remove_import) {
            return Err(stale());
        }
    }
    if let Some(id) = change.remove_import {
        for mut stored in records::all::<StoredStatement>(connection, user)? {
            if stored.statement.import_id == Some(id) {
                stored.statement.transactions_synced = false;
                records::put(connection, &stored)?;
            }
        }
        records::delete(connection, Kind::Import, id)?;
    }
    if let Some(import) = &change.add_import {
        insert_import(connection, import)?;
    }
    let mut numbers = Numbers::strict(connection);
    for item in &change.insert {
        insert(&mut numbers, item)?;
    }
    for (item, seen) in &change.update {
        check_version(connection, item.id, *seen)?;
        insert(&mut numbers, item)?;
    }
    for (id, seen) in &change.delete {
        check_version(connection, *id, *seen)?;
        records::delete_transaction(connection, *id)?;
    }
    if let Some(id) = change.synced_statement {
        let statement: Option<StoredStatement> = records::get(connection, user, id)?;
        let mut stored = statement.ok_or_else(stale)?;
        stored.statement.transactions_synced = true;
        stored.statement.import_id = change.add_import.as_ref().map(|import| import.id);
        records::put(connection, &stored)?;
    }
    Ok(())
}

fn check_version(connection: &Connection, id: Uuid, seen: Timestamp) -> StoreResult<()> {
    let no = records::find(connection, Kind::Transaction, id)?.ok_or_else(stale)?;
    let updated: Option<i64> = connection
        .prepare_cached("SELECT updated FROM transactions WHERE no = ?")?
        .query_row([no], |row| row.get(0))
        .optional()?;
    if updated != Some(seen.as_microsecond()) {
        return Err(stale());
    }
    Ok(())
}

pub fn insert_import(connection: &Connection, import: &TransactionImport) -> StoreResult<()> {
    records::find(connection, Kind::Account, import.account_id)?.ok_or_else(stale)?;
    records::put(connection, import)?;
    Ok(())
}

fn totals(
    connection: &Connection,
    user: UserId,
    account: Uuid,
    filter: &TransactionFilter,
) -> StoreResult<AccountTotals> {
    let conditions = Conditions::new(connection, user, filter)?;
    let account = records::find(connection, Kind::Account, account)?.unwrap_or(-1);
    let mut totals = AccountTotals::default();
    for part in conditions.indexed() {
        let sql = format!(
            "SELECT coalesce(sum(CASE destination WHEN {account} THEN amount END), 0),
               coalesce(sum(CASE source WHEN {account} THEN amount END), 0), count(*)
             FROM transactions{}",
            part.sql
        );
        let (credit, debit, count): (i64, i64, i64) = connection
            .prepare_cached(&sql)?
            .query_row(params_from_iter(&part.values), |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?;
        totals.credit += credit;
        totals.debit += debit;
        totals.count += count.unsigned_abs();
    }
    Ok(totals)
}

fn balances(connection: &Connection, on: Date) -> StoreResult<HashMap<Uuid, i64>> {
    let mut ids = Ids::new(connection);
    let mut balances = HashMap::new();
    for (side, sign) in [("source", -1), ("destination", 1)] {
        let mut query = connection.prepare_cached(&format!(
            "SELECT {side}, sum(amount) FROM transactions INDEXED BY transactions_{side}
             WHERE date <= ? GROUP BY {side}"
        ))?;
        let mut rows = query.query([date_number(on)])?;
        while let Some(row) = rows.next()? {
            let amount: i64 = row.get(1)?;
            *balances.entry(ids.get(row.get(0)?)?).or_default() += sign * amount;
        }
    }
    Ok(balances)
}

fn first_date(connection: &Connection, account: Option<Uuid>) -> StoreResult<Option<Date>> {
    let first = if let Some(account) = account {
        let no = records::find(connection, Kind::Account, account)?.unwrap_or(-1);
        connection
            .prepare_cached(
                "SELECT min(date) FROM (
                   SELECT min(date) AS date FROM transactions WHERE source = ?1
                   UNION ALL SELECT min(date) FROM transactions WHERE destination = ?1)",
            )?
            .query_row([no], |row| row.get(0))?
    } else {
        connection
            .prepare_cached("SELECT min(date) FROM transactions")?
            .query_row([], |row| row.get::<_, Option<i64>>(0))?
    };
    first.map(number_date).transpose()
}

#[async_trait]
impl LedgerRepository for Store {
    async fn list(
        &self,
        user: UserId,
        filter: &TransactionFilter,
        page: Option<PaginationOptions>,
    ) -> DomainResult<PaginatedResult<Transaction>> {
        let filter = filter.clone();
        self.read("store.transactions.list.failed", move |connection| {
            list(connection, user, &filter, page)
        })
        .await
    }

    async fn find(&self, user: UserId, ids: &[Uuid]) -> DomainResult<Vec<Transaction>> {
        let ids = ids.to_vec();
        self.read("store.transactions.find.failed", move |connection| {
            let mut items = Vec::new();
            for id in ids {
                if let Some(no) = records::find(connection, Kind::Transaction, id)? {
                    items.extend(get(connection, user, no)?);
                }
            }
            Ok(items)
        })
        .await
    }

    async fn apply(&self, user: UserId, change: LedgerChange) -> DomainResult<()> {
        self.write("store.transactions.apply.failed", move |connection| {
            apply(connection, user, &change)
        })
        .await
    }

    async fn totals(
        &self,
        user: UserId,
        account: Uuid,
        filter: &TransactionFilter,
    ) -> DomainResult<AccountTotals> {
        let filter = filter.clone();
        self.read("store.transactions.totals.failed", move |connection| {
            totals(connection, user, account, &filter)
        })
        .await
    }

    async fn balances(&self, _: UserId, on: Date) -> DomainResult<HashMap<Uuid, i64>> {
        self.read("store.transactions.balances.failed", move |connection| {
            balances(connection, on)
        })
        .await
    }

    async fn first_date(&self, _: UserId, account: Option<Uuid>) -> DomainResult<Option<Date>> {
        self.read("store.transactions.first-date.failed", move |connection| {
            first_date(connection, account)
        })
        .await
    }

    async fn insert_import(&self, import: &TransactionImport) -> DomainResult<()> {
        let import = import.clone();
        self.write("store.imports.insert.failed", move |connection| {
            insert_import(connection, &import)
        })
        .await
    }

    async fn find_import(&self, user: UserId, id: Uuid) -> DomainResult<Option<TransactionImport>> {
        self.read("store.imports.find.failed", move |connection| {
            records::get(connection, user, id)
        })
        .await
    }
}
