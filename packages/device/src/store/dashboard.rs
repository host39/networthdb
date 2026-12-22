use std::collections::HashMap;

use async_trait::async_trait;
use jiff::ToSpan;
use jiff::civil::Date;
use networthdb_core::domains::dashboard::Bucket;
use networthdb_core::domains::dashboard::repositories::{DashboardRepository, LedgerGroup};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainResult, UserId};
use rusqlite::Connection;

use crate::store::Store;
use crate::store::error::StoreResult;
use crate::store::ledger::{date_number, number_date};
use crate::store::records::Ids;

#[async_trait]
impl DashboardRepository for Store {
    async fn groups(
        &self,
        _: UserId,
        range: Option<DateRange>,
        bucket: Bucket,
    ) -> DomainResult<Vec<LedgerGroup>> {
        self.read("store.dashboard.groups.failed", move |connection| {
            groups(connection, range, bucket)
        })
        .await
    }
}

fn groups(
    connection: &Connection,
    range: Option<DateRange>,
    bucket: Bucket,
) -> StoreResult<Vec<LedgerGroup>> {
    let (from, to) = range.map_or((0, i64::MAX), |range| {
        (date_number(range.from), date_number(range.to))
    });
    let mut query = connection.prepare_cached(
        "SELECT date, source, destination, category, subcategory, amount
         FROM transactions INDEXED BY transactions_date WHERE date BETWEEN ? AND ?",
    )?;
    let mut rows = query.query([from, to])?;
    type Key = (i64, i64, Option<i64>, Option<i64>);
    let mut groups: HashMap<(Date, Key), (i64, u64)> = HashMap::new();
    let mut day = (0, Date::ZERO);
    while let Some(row) = rows.next()? {
        // They come by date.
        let date = row.get(0)?;
        if date != day.0 {
            day = (date, first_day(number_date(date)?, bucket));
        }
        let key = (row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?);
        let group = groups.entry((day.1, key)).or_default();
        group.0 += row.get::<_, i64>(5)?;
        group.1 += 1;
    }
    let mut ids = Ids::new(connection);
    groups
        .into_iter()
        .map(|((bucket_start, key), (amount, count))| {
            Ok(LedgerGroup {
                bucket_start,
                source_account_id: ids.get(key.0)?,
                destination_account_id: ids.get(key.1)?,
                category_id: ids.get_some(key.2)?,
                subcategory_id: ids.get_some(key.3)?,
                amount,
                count,
            })
        })
        .collect()
}

fn first_day(date: Date, bucket: Bucket) -> Date {
    match bucket {
        Bucket::Day => date,
        Bucket::Week => date.saturating_sub(date.weekday().to_monday_zero_offset().days()),
        Bucket::Month => date.first_of_month(),
    }
}
