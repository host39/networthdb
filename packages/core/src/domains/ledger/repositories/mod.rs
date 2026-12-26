use std::collections::HashMap;

use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::Deserialize;
use uuid::Uuid;

use crate::domains::ledger::entities::{Transaction, TransactionImport};
use crate::shared::dates::DateRange;
use crate::shared::errors::DomainResult;
use crate::shared::types::{PaginatedResult, PaginationOptions, UserId};

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct TransactionFilter {
    /// Either side of the transaction.
    pub account_id: Option<Uuid>,
    pub range: Option<DateRange>,
    /// Part of the description, in any case.
    pub word: Option<String>,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub source_account_id: Option<Uuid>,
    pub destination_account_id: Option<Uuid>,
    /// Either side too, beside `account_id`: what moved between the two.
    pub counterpart_account_id: Option<Uuid>,
    /// Only spending without a category.
    pub uncategorized_spend: bool,
    pub amount_min: Option<i64>,
    pub amount_max: Option<i64>,
}

/// Money in and out of one account.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AccountTotals {
    pub credit: i64,
    pub debit: i64,
    pub count: u64,
}

/// Changes that are written together or not at all, in the order of the fields.
#[derive(Clone, Debug, Default)]
pub struct LedgerChange {
    pub remove_import: Option<Uuid>,
    pub add_import: Option<TransactionImport>,
    pub insert: Vec<Transaction>,
    pub update: Vec<(Transaction, Timestamp)>,
    pub delete: Vec<(Uuid, Timestamp)>,
    /// The statement whose transactions `add_import` holds (or that has none).
    pub synced_statement: Option<Uuid>,
}

#[async_trait]
pub trait LedgerRepository: Send + Sync {
    /// Newest first: by date, then by creation.
    async fn list(
        &self,
        user: UserId,
        filter: &TransactionFilter,
        page: Option<PaginationOptions>,
    ) -> DomainResult<PaginatedResult<Transaction>>;
    async fn find(&self, user: UserId, ids: &[Uuid]) -> DomainResult<Vec<Transaction>>;
    async fn apply(&self, user: UserId, change: LedgerChange) -> DomainResult<()>;

    async fn totals(
        &self,
        user: UserId,
        account: Uuid,
        filter: &TransactionFilter,
    ) -> DomainResult<AccountTotals>;
    /// The balance of every account with a transaction up to and including `on`.
    async fn balances(&self, user: UserId, on: Date) -> DomainResult<HashMap<Uuid, i64>>;
    /// The date of the oldest transaction, of `account` or of all.
    async fn first_date(&self, user: UserId, account: Option<Uuid>) -> DomainResult<Option<Date>>;

    async fn insert_import(&self, import: &TransactionImport) -> DomainResult<()>;
    async fn find_import(&self, user: UserId, id: Uuid) -> DomainResult<Option<TransactionImport>>;
}
