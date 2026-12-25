use std::collections::HashMap;

use async_trait::async_trait;
use jiff::civil;
use jiff_sqlx::{Date, Timestamp, ToSqlx};
use networthdb_core::domains::ledger::entities::{
    Transaction, TransactionImport, TransactionInput,
};
use networthdb_core::domains::ledger::repositories::{
    AccountTotals, LedgerChange, LedgerRepository, TransactionFilter,
};
use networthdb_core::{DomainResult, PaginatedResult, PaginationOptions, UserId};
use sqlx::{FromRow, PgConnection, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::{failed, stale};

pub(super) const SELECT: &str = "SELECT transactions.*, ARRAY(
      SELECT tag_id FROM transaction_tags WHERE transaction_id = transactions.id ORDER BY tag_id
    ) AS tag_ids
    FROM transactions WHERE user_id = ";

/// Like the dashboard: from an instrument account to one that takes spending
/// (`AccountType::takes_spending`), which only system accounts do.
const UNCATEGORIZED_SPEND: &str = " AND category_id IS NULL
    AND EXISTS (SELECT FROM accounts WHERE id = source_account_id
      AND account_type NOT IN ('unknown', 'revenue', 'expense', 'tumbler'))
    AND EXISTS (SELECT FROM accounts WHERE id = destination_account_id
      AND account_type IN ('unknown', 'expense', 'tumbler'))";

#[derive(Clone)]
pub struct SqlxLedgerRepository {
    pool: DbPool,
}

#[derive(FromRow)]
pub(super) struct TransactionRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    amount: i64,
    date: Date,
    id: Uuid,
    user_id: Uuid,
    source_account_id: Uuid,
    destination_account_id: Uuid,
    category_id: Option<Uuid>,
    subcategory_id: Option<Uuid>,
    import_id: Option<Uuid>,
    description: String,
    ref_no: Option<String>,
    tag_ids: Vec<Uuid>,
}

impl From<TransactionRow> for Transaction {
    fn from(row: TransactionRow) -> Self {
        Self {
            id: row.id,
            user_id: UserId::new(row.user_id),
            values: TransactionInput {
                date: row.date.to_jiff(),
                amount: row.amount,
                source_account_id: row.source_account_id,
                destination_account_id: row.destination_account_id,
                description: row.description,
                ref_no: row.ref_no,
                category_id: row.category_id,
                subcategory_id: row.subcategory_id,
                tag_ids: row.tag_ids,
            },
            import_id: row.import_id,
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        }
    }
}

impl SqlxLedgerRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

/// Continues a query that ends in `user_id = ` with the user and every condition of `filter`.
fn push_filter(query: &mut QueryBuilder<Postgres>, user: UserId, filter: &TransactionFilter) {
    query.push_bind(user.uuid());
    for id in [filter.account_id, filter.counterpart_account_id]
        .into_iter()
        .flatten()
    {
        query.push(" AND (source_account_id = ").push_bind(id);
        query
            .push(" OR destination_account_id = ")
            .push_bind(id)
            .push(")");
    }
    if filter.uncategorized_spend {
        query.push(UNCATEGORIZED_SPEND);
    }
    if let Some(range) = filter.range {
        query
            .push(" AND date BETWEEN ")
            .push_bind(range.from.to_sqlx());
        query.push(" AND ").push_bind(range.to.to_sqlx());
    }
    if let Some(word) = &filter.word {
        query
            .push(" AND strpos(lower(description), lower(")
            .push_bind(word.clone())
            .push(")) > 0");
    }
    for (column, id) in [
        (" AND category_id = ", filter.category_id),
        (" AND subcategory_id = ", filter.subcategory_id),
        (" AND source_account_id = ", filter.source_account_id),
        (
            " AND destination_account_id = ",
            filter.destination_account_id,
        ),
    ] {
        if let Some(id) = id {
            query.push(column).push_bind(id);
        }
    }
    if let Some(id) = filter.tag_id {
        query
            .push(" AND EXISTS (SELECT FROM transaction_tags WHERE transaction_id = transactions.id AND tag_id = ")
            .push_bind(id)
            .push(")");
    }
    if let Some(amount) = filter.amount_min {
        query.push(" AND amount >= ").push_bind(amount);
    }
    if let Some(amount) = filter.amount_max {
        query.push(" AND amount <= ").push_bind(amount);
    }
}

#[async_trait]
impl LedgerRepository for SqlxLedgerRepository {
    async fn list(
        &self,
        user: UserId,
        filter: &TransactionFilter,
        page: Option<PaginationOptions>,
    ) -> DomainResult<PaginatedResult<Transaction>> {
        let mut query = QueryBuilder::new(SELECT);
        push_filter(&mut query, user, filter);
        query.push(" ORDER BY date DESC, created_at DESC, id DESC");
        if let Some(page) = page {
            query.push(" LIMIT ").push_bind(i64::from(page.limit));
            query.push(" OFFSET ").push_bind(i64::from(page.offset));
        }
        let rows: Vec<TransactionRow> = query
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(failed("database.transactions.list.failed"))?;

        let total = if page.is_some() {
            let mut query = QueryBuilder::new("SELECT count(*) FROM transactions WHERE user_id = ");
            push_filter(&mut query, user, filter);
            let total: i64 = query
                .build_query_scalar()
                .fetch_one(&self.pool)
                .await
                .map_err(failed("database.transactions.count.failed"))?;
            total.unsigned_abs()
        } else {
            rows.len() as u64
        };
        Ok(PaginatedResult {
            items: rows.into_iter().map(Transaction::from).collect(),
            total,
        })
    }

    async fn find(&self, user: UserId, ids: &[Uuid]) -> DomainResult<Vec<Transaction>> {
        let mut query = QueryBuilder::<Postgres>::new(SELECT);
        query.push_bind(user.uuid());
        query
            .push(" AND id = ANY(")
            .push_bind(ids.to_vec())
            .push(")");
        let rows: Vec<TransactionRow> = query
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(failed("database.transactions.find.failed"))?;
        Ok(rows.into_iter().map(Transaction::from).collect())
    }

    async fn apply(&self, user: UserId, change: LedgerChange) -> DomainResult<()> {
        let key = "database.transactions.apply.failed";
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        if let Some(id) = change.synced_statement {
            // Two syncs at once would each add the transactions and remove only the old ones.
            let import: Option<Option<Uuid>> = sqlx::query_scalar(
                "SELECT import_id FROM statements WHERE user_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(user.uuid())
            .bind(id)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failed(key))?;
            if import != Some(change.remove_import) {
                return Err(stale());
            }
        }
        if let Some(id) = change.remove_import {
            sqlx::query(
                "UPDATE statements SET transactions_synced = false
                 WHERE user_id = $1 AND import_id = $2",
            )
            .bind(user.uuid())
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(failed(key))?;
            sqlx::query("DELETE FROM transaction_imports WHERE user_id = $1 AND id = $2")
                .bind(user.uuid())
                .bind(id)
                .execute(&mut *transaction)
                .await
                .map_err(failed(key))?;
        }
        if let Some(import) = &change.add_import {
            insert_import(&mut transaction, import)
                .await
                .map_err(failed(key))?;
        }
        if !change.insert.is_empty() {
            insert(&mut transaction, &change.insert)
                .await
                .map_err(failed(key))?;
        }
        if !change.update.is_empty() {
            let updated = update(&mut transaction, user, &change.update)
                .await
                .map_err(failed(key))?;
            if updated != change.update.len() as u64 {
                return Err(stale());
            }
        }
        if !change.delete.is_empty() {
            let ids: Vec<_> = change.delete.iter().map(|(id, _)| *id).collect();
            let seen: Vec<_> = change
                .delete
                .iter()
                .map(|(_, seen)| seen.to_sqlx())
                .collect();
            let deleted = sqlx::query(
                "DELETE FROM transactions USING unnest($2::uuid[], $3::timestamptz[]) AS seen(id, updated_at)
                 WHERE user_id = $1 AND transactions.id = seen.id
                   AND transactions.updated_at = seen.updated_at",
            )
            .bind(user.uuid())
            .bind(ids)
            .bind(seen)
            .execute(&mut *transaction)
            .await
            .map_err(failed(key))?;
            if deleted.rows_affected() != change.delete.len() as u64 {
                return Err(stale());
            }
        }
        if let Some(id) = change.synced_statement {
            sqlx::query(
                "UPDATE statements SET transactions_synced = true, import_id = $3
                 WHERE user_id = $1 AND id = $2",
            )
            .bind(user.uuid())
            .bind(id)
            .bind(change.add_import.map(|import| import.id))
            .execute(&mut *transaction)
            .await
            .map_err(failed(key))?;
        }
        transaction.commit().await.map_err(failed(key))
    }

    async fn totals(
        &self,
        user: UserId,
        account: Uuid,
        filter: &TransactionFilter,
    ) -> DomainResult<AccountTotals> {
        let mut query = QueryBuilder::new(
            "SELECT coalesce(sum(amount) FILTER (WHERE destination_account_id = ",
        );
        query.push_bind(account);
        query.push("), 0)::bigint, coalesce(sum(amount) FILTER (WHERE source_account_id = ");
        query.push_bind(account);
        query.push("), 0)::bigint, count(*) FROM transactions WHERE user_id = ");
        push_filter(&mut query, user, filter);
        let (credit, debit, count): (i64, i64, i64) = query
            .build_query_as()
            .fetch_one(&self.pool)
            .await
            .map_err(failed("database.transactions.totals.failed"))?;
        Ok(AccountTotals {
            credit,
            debit,
            count: count.unsigned_abs(),
        })
    }

    async fn balances(&self, user: UserId, on: civil::Date) -> DomainResult<HashMap<Uuid, i64>> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT account_id, sum(change)::bigint FROM (
               SELECT destination_account_id AS account_id, sum(amount) AS change
               FROM transactions WHERE user_id = $1 AND date <= $2 GROUP BY 1
               UNION ALL
               SELECT source_account_id, -sum(amount)
               FROM transactions WHERE user_id = $1 AND date <= $2 GROUP BY 1
             ) AS sides GROUP BY 1",
        )
        .bind(user.uuid())
        .bind(on.to_sqlx())
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.transactions.balances.failed"))?;
        Ok(rows.into_iter().collect())
    }

    async fn first_date(
        &self,
        user: UserId,
        account: Option<Uuid>,
    ) -> DomainResult<Option<civil::Date>> {
        let mut query = QueryBuilder::new("SELECT min(date) FROM transactions WHERE user_id = ");
        let filter = TransactionFilter {
            account_id: account,
            ..TransactionFilter::default()
        };
        push_filter(&mut query, user, &filter);
        let date: Option<Date> = query
            .build_query_scalar()
            .fetch_one(&self.pool)
            .await
            .map_err(failed("database.transactions.first-date.failed"))?;
        Ok(date.map(Date::to_jiff))
    }

    async fn insert_import(&self, import: &TransactionImport) -> DomainResult<()> {
        let key = "database.imports.insert.failed";
        let mut connection = self.pool.acquire().await.map_err(failed(key))?;
        insert_import(&mut connection, import)
            .await
            .map_err(failed(key))
    }

    async fn find_import(&self, user: UserId, id: Uuid) -> DomainResult<Option<TransactionImport>> {
        let row: Option<(Timestamp, Uuid)> = sqlx::query_as(
            "SELECT created_at, account_id FROM transaction_imports WHERE user_id = $1 AND id = $2",
        )
        .bind(user.uuid())
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(failed("database.imports.find.failed"))?;
        Ok(row.map(|(created_at, account_id)| TransactionImport {
            id,
            user_id: user,
            account_id,
            created_at: created_at.to_jiff(),
        }))
    }
}

pub(super) async fn insert_import(
    connection: &mut PgConnection,
    import: &TransactionImport,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO transaction_imports (created_at, id, user_id, account_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(import.created_at.to_sqlx())
    .bind(import.id)
    .bind(import.user_id.uuid())
    .bind(import.account_id)
    .execute(connection)
    .await?;
    Ok(())
}

/// Binds `$1` to `$12`: one array per column of `items`.
macro_rules! bind_columns {
    ($query:expr, $items:expr) => {{
        macro_rules! column {
            ($item:ident => $value:expr) => {
                ($items).map(|$item| $value).collect::<Vec<_>>()
            };
        }
        $query
            .bind(column!(item => item.created_at.to_sqlx()))
            .bind(column!(item => item.updated_at.to_sqlx()))
            .bind(column!(item => item.values.amount))
            .bind(column!(item => item.values.date.to_sqlx()))
            .bind(column!(item => item.id))
            .bind(column!(item => item.values.source_account_id))
            .bind(column!(item => item.values.destination_account_id))
            .bind(column!(item => item.values.category_id))
            .bind(column!(item => item.values.subcategory_id))
            .bind(column!(item => item.import_id))
            .bind(column!(item => item.values.description.as_str()))
            .bind(column!(item => item.values.ref_no.as_deref()))
    }};
}

pub(super) async fn insert(
    connection: &mut PgConnection,
    items: &[Transaction],
) -> sqlx::Result<()> {
    let user = items[0].user_id;
    let query = sqlx::query(
        "INSERT INTO transactions (created_at, updated_at, amount, date, id, source_account_id,
           destination_account_id, category_id, subcategory_id, import_id, description, ref_no,
           user_id)
         SELECT *, $13 FROM unnest($1::timestamptz[], $2::timestamptz[], $3::bigint[], $4::date[],
           $5::uuid[], $6::uuid[], $7::uuid[], $8::uuid[], $9::uuid[], $10::uuid[], $11::text[],
           $12::text[])",
    );
    bind_columns!(query, items.iter())
        .bind(user.uuid())
        .execute(&mut *connection)
        .await?;
    insert_tags(connection, user, items.iter()).await
}

/// Returns how many of `items` still exist.
async fn update(
    connection: &mut PgConnection,
    user: UserId,
    items: &[(Transaction, jiff::Timestamp)],
) -> sqlx::Result<u64> {
    let query = sqlx::query(
        "UPDATE transactions SET updated_at = new.updated_at, amount = new.amount, date = new.date,
           source_account_id = new.source_account_id,
           destination_account_id = new.destination_account_id, category_id = new.category_id,
           subcategory_id = new.subcategory_id, description = new.description, ref_no = new.ref_no
         FROM unnest($1::timestamptz[], $2::timestamptz[], $3::bigint[], $4::date[], $5::uuid[],
           $6::uuid[], $7::uuid[], $8::uuid[], $9::uuid[], $10::uuid[], $11::text[], $12::text[],
           $14::timestamptz[])
           AS new (created_at, updated_at, amount, date, id, source_account_id,
             destination_account_id, category_id, subcategory_id, import_id, description, ref_no, seen)
         WHERE transactions.id = new.id AND transactions.user_id = $13
           AND transactions.updated_at = new.seen",
    );
    let rows = || items.iter().map(|(item, _)| item);
    let seen: Vec<_> = items.iter().map(|(_, seen)| seen.to_sqlx()).collect();
    let result = bind_columns!(query, rows())
        .bind(user.uuid())
        .bind(seen)
        .execute(&mut *connection)
        .await?;
    if result.rows_affected() != items.len() as u64 {
        return Ok(result.rows_affected());
    }
    sqlx::query("DELETE FROM transaction_tags WHERE user_id = $1 AND transaction_id = ANY($2)")
        .bind(user.uuid())
        .bind(rows().map(|item| item.id).collect::<Vec<_>>())
        .execute(&mut *connection)
        .await?;
    insert_tags(connection, user, rows()).await?;
    Ok(result.rows_affected())
}

async fn insert_tags<'a>(
    connection: &mut PgConnection,
    user: UserId,
    items: impl Iterator<Item = &'a Transaction>,
) -> sqlx::Result<()> {
    let (transactions, tags): (Vec<Uuid>, Vec<Uuid>) = items
        .flat_map(|item| item.values.tag_ids.iter().map(|tag| (item.id, *tag)))
        .unzip();
    if tags.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO transaction_tags (user_id, transaction_id, tag_id)
         SELECT $1, * FROM unnest($2::uuid[], $3::uuid[])",
    )
    .bind(user.uuid())
    .bind(transactions)
    .bind(tags)
    .execute(connection)
    .await?;
    Ok(())
}
