use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::accounts::AccountType;

/// The step of the series; weeks start on Monday.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Bucket {
    Day,
    Week,
    Month,
}

/// Amounts are in minor units.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub from: Date,
    pub to: Date,
    pub bucket: Bucket,
    pub cashflow: Cashflow,
    pub spend_by_category: Vec<NamedAmount>,
    pub spend_by_subcategory: Vec<NamedAmount>,
    pub spend_by_account: Vec<AccountAmount>,
    pub income_by_category: Vec<NamedAmount>,
    pub series: Vec<SeriesPoint>,
    pub net_worth: NetWorth,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Cashflow {
    pub income: i64,
    pub spend: i64,
    pub net: i64,
    pub transfer: i64,
    pub income_count: u64,
    pub spend_count: u64,
    pub transfer_count: u64,
    pub uncategorized_spend: i64,
    pub uncategorized_spend_count: u64,
    /// Income and spending whose other side is the Unknown account.
    pub unknown_counterpart: i64,
    pub unknown_counterpart_count: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NamedAmount {
    /// `null` for what has no category.
    pub id: Option<Uuid>,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub amount: i64,
    pub transaction_count: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AccountAmount {
    pub account_id: Uuid,
    pub label: String,
    pub account_type: AccountType,
    pub amount: i64,
    pub transaction_count: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SeriesPoint {
    pub bucket_start: Date,
    pub income: i64,
    pub spend: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NetWorth {
    pub opening: i64,
    pub closing: i64,
    pub change: i64,
    pub by_type: Vec<TypeAmount>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TypeAmount {
    pub account_type: AccountType,
    pub amount: i64,
}
