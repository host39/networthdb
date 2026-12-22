use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domains::rules::entities::{Action, Condition};
use crate::shared::errors::DomainResult;
use crate::shared::text;
use crate::shared::types::UserId;

const MAX_TITLE: usize = 128;
const MAX_DESCRIPTION: usize = 2048;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleGroupInput {
    pub title: String,
    pub description: Option<String>,
    /// Lower runs first.
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleGroup {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    #[serde(flatten)]
    pub values: RuleGroupInput,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleInput {
    pub title: String,
    pub description: Option<String>,
    /// Lower runs first.
    pub sort_order: i32,
    pub active: bool,
    /// Skips every later rule once this one matched.
    pub stop_processing: bool,
    pub run_on_create: bool,
    pub when: Condition,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub group_id: Uuid,
    #[serde(flatten)]
    pub values: RuleInput,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl RuleGroup {
    pub fn new(user_id: UserId, values: RuleGroupInput, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            values: values.checked()?,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn updated(self, values: RuleGroupInput, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            values: values.checked()?,
            updated_at: now,
            ..self
        })
    }
}

impl Rule {
    pub fn new(
        user_id: UserId,
        group_id: Uuid,
        values: RuleInput,
        now: Timestamp,
    ) -> DomainResult<Self> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            group_id,
            values: values.checked()?,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn updated(self, values: RuleInput, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            values: values.checked()?,
            updated_at: now,
            ..self
        })
    }
}

impl RuleGroupInput {
    fn checked(self) -> DomainResult<Self> {
        Ok(Self {
            title: checked_title(&self.title)?,
            description: checked_description(self.description.as_deref())?,
            ..self
        })
    }
}

impl RuleInput {
    fn checked(self) -> DomainResult<Self> {
        Ok(Self {
            title: checked_title(&self.title)?,
            description: checked_description(self.description.as_deref())?,
            ..self
        })
    }
}

fn checked_title(title: &str) -> DomainResult<String> {
    text::required(title, "title", MAX_TITLE, "Title is empty or too long.")
}

fn checked_description(description: Option<&str>) -> DomainResult<Option<String>> {
    text::optional(
        description,
        "description",
        MAX_DESCRIPTION,
        "Description is too long.",
    )
}
