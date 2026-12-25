use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::accounts::AccountType;
use crate::taxonomy::TaxonomyRef;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TransactionParty {
    pub id: Uuid,
    pub label: String,
    pub account_type: AccountType,
}

/// Money from `source` to `destination`, in minor units.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: Uuid,
    pub date: Date,
    pub amount: i64,
    pub source: TransactionParty,
    pub destination: TransactionParty,
    pub description: String,
    pub ref_no: Option<String>,
    pub import_id: Option<Uuid>,
    pub category: Option<TaxonomyRef>,
    pub subcategory: Option<TaxonomyRef>,
    pub tags: Vec<TaxonomyRef>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct TransactionInput {
    pub date: Date,
    /// In minor units, above zero.
    pub amount: i64,
    pub source_account_id: Uuid,
    pub destination_account_id: Uuid,
    pub description: String,
    pub ref_no: Option<String>,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct BatchTransactionsRequest {
    pub import_id: Uuid,
    pub items: Vec<TransactionInput>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct TransactionUpdate {
    pub id: Uuid,
    #[serde(flatten)]
    pub values: TransactionInput,
    // The version shown to the person before the edit.
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct UpdateTransactionsRequest {
    pub items: Vec<TransactionUpdate>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UpdatedTransactions {
    pub updated: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct DeleteTransactionsRequest {
    pub ids: Vec<Uuid>,
    // The versions shown to the person before the deletion.
    pub versions: Option<BTreeMap<Uuid, Timestamp>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeletedTransactions {
    pub deleted: u64,
}

/// A batch of transactions that is deleted as one.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TransactionImport {
    pub id: Uuid,
    pub account_id: Uuid,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RangeSummary {
    pub from: Date,
    pub to: Date,
    pub opening: i64,
    pub closing: i64,
    pub amount_credit: i64,
    pub amount_debit: i64,
    pub transaction_count: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub on: Date,
    pub balance: i64,
}
