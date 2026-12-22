use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::shared::errors::DomainResult;
use crate::shared::text;
use crate::shared::types::UserId;

const MAX_NAME: usize = 64;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    /// `None` for a root category. A category with a parent cannot be a parent.
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Category {
    pub fn new(
        user_id: UserId,
        parent_id: Option<Uuid>,
        name: &str,
        now: Timestamp,
    ) -> DomainResult<Self> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            parent_id,
            name: checked_name(name)?,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn renamed(self, name: &str, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            name: checked_name(name)?,
            updated_at: now,
            ..self
        })
    }
}

impl Tag {
    pub fn new(user_id: UserId, name: &str, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            name: checked_name(name)?,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn renamed(self, name: &str, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            name: checked_name(name)?,
            updated_at: now,
            ..self
        })
    }
}

fn checked_name(name: &str) -> DomainResult<String> {
    text::required(name, "name", MAX_NAME, "Name is empty or too long.")
}
