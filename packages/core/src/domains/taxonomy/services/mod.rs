use std::collections::HashMap;
use std::sync::Arc;

use uuid::Uuid;

use crate::domains::taxonomy::entities::{Category, Tag};
use crate::domains::taxonomy::repositories::TaxonomyRepository;
use crate::ports::clock::Clock;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

const DEFAULT_CATEGORIES: [(&str, &[&str]); 8] = [
    ("Food", &["Groceries", "Dining"]),
    ("Transport", &["Fuel", "Transit"]),
    ("Housing", &["Rent", "Utilities"]),
    ("Income", &["Salary"]),
    ("Health", &[]),
    ("Shopping", &[]),
    ("Transfers", &[]),
    ("Other", &[]),
];

#[derive(Clone)]
pub struct TaxonomyService {
    repository: Arc<dyn TaxonomyRepository>,
    clock: Arc<dyn Clock>,
}

impl TaxonomyService {
    pub fn new(repository: Arc<dyn TaxonomyRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repository, clock }
    }

    pub async fn directory(&self, user: UserId) -> DomainResult<TaxonomyDirectory> {
        Ok(TaxonomyDirectory::new(
            self.repository.categories(user).await?,
            self.repository.tags(user).await?,
        ))
    }

    /// The owner's categories by name. An owner without any gets the default ones.
    pub async fn categories(
        &self,
        user: UserId,
        parent: Option<Uuid>,
        search: Option<&str>,
    ) -> DomainResult<Vec<Category>> {
        let mut categories = self.repository.categories(user).await?;
        if categories.is_empty() {
            self.add_defaults(user).await?;
            categories = self.repository.categories(user).await?;
        }
        categories.retain(|category| {
            parent.is_none_or(|parent| category.parent_id == Some(parent))
                && matches(&category.name, search)
        });
        Ok(categories)
    }

    pub async fn create_category(
        &self,
        user: UserId,
        parent: Option<Uuid>,
        name: &str,
    ) -> DomainResult<Category> {
        if let Some(parent) = parent
            && self.category(user, parent).await?.parent_id.is_some()
        {
            return Err(
                DomainError::validation("Parent category must be a root category.")
                    .with_field("parentId"),
            );
        }
        let category = Category::new(user, parent, name, self.clock.now())?;
        self.repository
            .insert_categories(std::slice::from_ref(&category))
            .await?;
        Ok(category)
    }

    pub async fn rename_category(
        &self,
        user: UserId,
        id: Uuid,
        name: &str,
    ) -> DomainResult<Category> {
        let category = self.category(user, id).await?;
        let category = category.renamed(name, self.clock.now())?;
        self.repository.update_category(&category).await?;
        Ok(category)
    }

    pub async fn delete_category(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        if self.repository.delete_category(user, id).await? {
            Ok(())
        } else {
            Err(missing_category(id))
        }
    }

    pub async fn tags(&self, user: UserId, search: Option<&str>) -> DomainResult<Vec<Tag>> {
        let mut tags = self.repository.tags(user).await?;
        tags.retain(|tag| matches(&tag.name, search));
        Ok(tags)
    }

    pub async fn create_tag(&self, user: UserId, name: &str) -> DomainResult<Tag> {
        let tag = Tag::new(user, name, self.clock.now())?;
        self.repository.insert_tag(&tag).await?;
        Ok(tag)
    }

    pub async fn rename_tag(&self, user: UserId, id: Uuid, name: &str) -> DomainResult<Tag> {
        let tags = self.repository.tags(user).await?;
        let tag = tags.into_iter().find(|tag| tag.id == id);
        let tag = tag
            .ok_or_else(|| missing_tag(id))?
            .renamed(name, self.clock.now())?;
        self.repository.update_tag(&tag).await?;
        Ok(tag)
    }

    pub async fn delete_tag(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        if self.repository.delete_tag(user, id).await? {
            Ok(())
        } else {
            Err(missing_tag(id))
        }
    }

    pub async fn category(&self, user: UserId, id: Uuid) -> DomainResult<Category> {
        let categories = self.repository.categories(user).await?;
        categories
            .into_iter()
            .find(|category| category.id == id)
            .ok_or_else(|| missing_category(id))
    }

    pub async fn tag(&self, user: UserId, id: Uuid) -> DomainResult<Tag> {
        let tags = self.repository.tags(user).await?;
        tags.into_iter()
            .find(|tag| tag.id == id)
            .ok_or_else(|| missing_tag(id))
    }

    async fn add_defaults(&self, user: UserId) -> DomainResult<()> {
        let now = self.clock.now();
        let mut categories = Vec::new();
        for (name, children) in DEFAULT_CATEGORIES {
            let root = Category::new(user, None, name, now)?;
            for child in children {
                categories.push(Category::new(user, Some(root.id), child, now)?);
            }
            categories.push(root);
        }
        // Parents first: a child refers to its parent.
        categories.sort_by_key(|category| category.parent_id.is_some());
        match self.repository.insert_categories(&categories).await {
            // Another request of the same owner added them first.
            Err(error) if error.code() == "NAME_TAKEN" => Ok(()),
            result => result,
        }
    }
}

/// The categories and tags of one owner.
#[derive(Clone, Debug, Default)]
pub struct TaxonomyDirectory {
    categories: HashMap<Uuid, Category>,
    tags: HashMap<Uuid, Tag>,
}

impl TaxonomyDirectory {
    pub fn new(categories: Vec<Category>, tags: Vec<Tag>) -> Self {
        Self {
            categories: categories.into_iter().map(|item| (item.id, item)).collect(),
            tags: tags.into_iter().map(|item| (item.id, item)).collect(),
        }
    }

    pub fn category(&self, id: Uuid) -> Option<&Category> {
        self.categories.get(&id)
    }

    pub fn tag(&self, id: Uuid) -> Option<&Tag> {
        self.tags.get(&id)
    }

    /// Checks what a transaction refers to: a root category, one of its children, known tags.
    pub fn check(
        &self,
        category: Option<Uuid>,
        subcategory: Option<Uuid>,
        tags: &[Uuid],
    ) -> DomainResult<()> {
        if let Some(id) = category {
            let found = self.category(id).ok_or_else(|| missing_category(id))?;
            if found.parent_id.is_some() {
                return Err(DomainError::validation("Category must be a root category.")
                    .with_field("categoryId"));
            }
        }
        if let Some(id) = subcategory {
            let found = self.category(id).ok_or_else(|| missing_category(id))?;
            if found.parent_id.is_none() || found.parent_id != category {
                return Err(DomainError::validation(
                    "Subcategory does not belong to the selected category.",
                )
                .with_field("subcategoryId"));
            }
        }
        match tags.iter().find(|id| !self.tags.contains_key(id)) {
            Some(id) => Err(missing_tag(*id)),
            None => Ok(()),
        }
    }
}

fn matches(name: &str, search: Option<&str>) -> bool {
    search.is_none_or(|text| name.to_lowercase().contains(&text.trim().to_lowercase()))
}

fn missing_category(id: Uuid) -> DomainError {
    DomainError::not_found("Category", id.to_string())
}

fn missing_tag(id: Uuid) -> DomainError {
    DomainError::not_found("Tag", id.to_string())
}
