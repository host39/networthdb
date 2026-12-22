use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::taxonomy::entities::{Category, Tag};
use crate::shared::errors::DomainResult;
use crate::shared::types::UserId;

/// Names are unique in any case: tags per owner, categories per owner and parent. A repeated name
/// is a business rule error with the code `NAME_TAKEN`.
#[async_trait]
pub trait TaxonomyRepository: Send + Sync {
    /// Ordered by name.
    async fn categories(&self, user: UserId) -> DomainResult<Vec<Category>>;
    async fn insert_categories(&self, categories: &[Category]) -> DomainResult<()>;
    async fn update_category(&self, category: &Category) -> DomainResult<()>;
    /// Deletes the category with its children and clears them from transactions. `false` when
    /// there is none.
    async fn delete_category(&self, user: UserId, id: Uuid) -> DomainResult<bool>;

    /// Ordered by name.
    async fn tags(&self, user: UserId) -> DomainResult<Vec<Tag>>;
    async fn insert_tag(&self, tag: &Tag) -> DomainResult<()>;
    async fn update_tag(&self, tag: &Tag) -> DomainResult<()>;
    async fn delete_tag(&self, user: UserId, id: Uuid) -> DomainResult<bool>;
}
