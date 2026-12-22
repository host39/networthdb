use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::rules::entities::{Rule, RuleGroup};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

/// Lists are in the order the rules run: by sort order, creation and id.
#[async_trait]
pub trait RuleRepository: Send + Sync {
    async fn groups(&self, user: UserId) -> DomainResult<Vec<RuleGroup>>;
    async fn insert_group(&self, group: &RuleGroup) -> DomainResult<()>;
    async fn update_group(&self, group: &RuleGroup) -> DomainResult<()>;
    /// Deletes the group with its rules. `false` when there is none.
    async fn delete_group(&self, user: UserId, id: Uuid) -> DomainResult<bool>;

    async fn rules(&self, user: UserId) -> DomainResult<Vec<Rule>>;
    async fn insert_rule(&self, rule: &Rule) -> DomainResult<()>;
    async fn update_rule(&self, rule: &Rule) -> DomainResult<()>;
    async fn delete_rule(&self, user: UserId, id: Uuid) -> DomainResult<bool>;
}
