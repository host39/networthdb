use async_trait::async_trait;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::dashboard::Bucket;
use crate::shared::dates::DateRange;
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

/// The transactions of one bucket that share their accounts and categories.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LedgerGroup {
    /// The first day of the bucket.
    pub bucket_start: Date,
    pub source_account_id: Uuid,
    pub destination_account_id: Uuid,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    pub amount: i64,
    pub count: u64,
}

#[async_trait]
pub trait DashboardRepository: Send + Sync {
    /// Every transaction of `user`, or those in `range`.
    async fn groups(
        &self,
        user: UserId,
        range: Option<DateRange>,
        bucket: Bucket,
    ) -> DomainResult<Vec<LedgerGroup>>;
}
