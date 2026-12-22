use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::transactions::TransactionInput;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RuleGroup {
    pub id: Uuid,
    pub sort_order: i32,
    pub active: bool,
    pub title: String,
    pub description: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: Uuid,
    pub group_id: Uuid,
    pub sort_order: i32,
    pub active: bool,
    pub stop_processing: bool,
    pub run_on_create: bool,
    pub title: String,
    pub description: Option<String>,
    /// `{ op: "and" | "or", items }` or one `{ type, ... }` trigger.
    #[schema(value_type = Object)]
    pub when: Value,
    /// `{ type, ... }` actions, in order.
    #[schema(value_type = Vec<Object>)]
    pub actions: Vec<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct CreateRuleGroupRequest {
    pub title: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
}

/// Fields left out keep their value.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct UpdateRuleGroupRequest {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "crate::nullable")]
    pub description: Option<Option<String>>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct CreateRuleRequest {
    pub group_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
    pub stop_processing: Option<bool>,
    pub run_on_create: Option<bool>,
    #[schema(value_type = Object)]
    pub when: Value,
    #[schema(value_type = Vec<Object>)]
    pub actions: Vec<Value>,
}

/// Fields left out keep their value.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct UpdateRuleRequest {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "crate::nullable")]
    pub description: Option<Option<String>>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
    pub stop_processing: Option<bool>,
    pub run_on_create: Option<bool>,
    #[schema(value_type = Option<Object>)]
    pub when: Option<Value>,
    #[schema(value_type = Option<Vec<Object>>)]
    pub actions: Option<Vec<Value>>,
}

/// Which transactions to run the rules on: all of them without a filter.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct ApplyRulesRequest {
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub account_id: Option<Uuid>,
    pub word: Option<String>,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    /// Counts what would change and changes nothing.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub matched: u64,
    pub mutated: u64,
    pub deleted: u64,
    pub skipped: u64,
    pub account_ids: Vec<Uuid>,
    pub earliest_date: Option<Date>,
    pub warnings: Vec<String>,
    pub dry_run: bool,
}

/// Tries a rule that is not saved on a transaction that is not saved.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TestRuleRequest {
    #[schema(value_type = Object)]
    pub when: Value,
    #[schema(value_type = Vec<Object>)]
    pub actions: Vec<Value>,
    pub transaction: TransactionInput,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RuleTest {
    pub matched: bool,
    #[schema(value_type = Vec<Object>)]
    pub actions: Vec<Value>,
    pub warnings: Vec<String>,
}
