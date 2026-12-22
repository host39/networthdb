use async_trait::async_trait;
use jiff_sqlx::{Date, ToSqlx};
use networthdb_core::domains::dashboard::Bucket;
use networthdb_core::domains::dashboard::repositories::{DashboardRepository, LedgerGroup};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainResult, UserId};
use sqlx::FromRow;
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::failed;

#[derive(Clone)]
pub struct SqlxDashboardRepository {
    pool: DbPool,
}

#[derive(FromRow)]
struct GroupRow {
    bucket_start: Date,
    source_account_id: Uuid,
    destination_account_id: Uuid,
    category_id: Option<Uuid>,
    subcategory_id: Option<Uuid>,
    amount: i64,
    count: i64,
}

impl SqlxDashboardRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DashboardRepository for SqlxDashboardRepository {
    async fn groups(
        &self,
        user: UserId,
        range: Option<DateRange>,
        bucket: Bucket,
    ) -> DomainResult<Vec<LedgerGroup>> {
        let rows: Vec<GroupRow> = sqlx::query_as(
            "SELECT date_trunc($2, date::timestamp)::date AS bucket_start, source_account_id,
               destination_account_id, category_id, subcategory_id,
               sum(amount)::bigint AS amount, count(*) AS count
             FROM transactions
             WHERE user_id = $1 AND date BETWEEN coalesce($3, '-infinity') AND coalesce($4, 'infinity')
             GROUP BY 1, 2, 3, 4, 5",
        )
        .bind(user.uuid())
        .bind(match bucket {
            Bucket::Day => "day",
            Bucket::Week => "week",
            Bucket::Month => "month",
        })
        .bind(range.map(|range| range.from.to_sqlx()))
        .bind(range.map(|range| range.to.to_sqlx()))
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.dashboard.groups.failed"))?;
        Ok(rows
            .into_iter()
            .map(|row| LedgerGroup {
                bucket_start: row.bucket_start.to_jiff(),
                source_account_id: row.source_account_id,
                destination_account_id: row.destination_account_id,
                category_id: row.category_id,
                subcategory_id: row.subcategory_id,
                amount: row.amount,
                count: row.count.unsigned_abs(),
            })
            .collect())
    }
}
