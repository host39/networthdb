use async_trait::async_trait;
use networthdb_core::domains::taxonomy::entities::{Category, Tag};
use networthdb_core::domains::taxonomy::repositories::TaxonomyRepository;
use networthdb_core::{DomainError, DomainResult, UserId};
use rusqlite::Connection;
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::{StoreError, StoreResult, stale};
use crate::store::records::{self, Kind};

#[async_trait]
impl TaxonomyRepository for Store {
    async fn categories(&self, user: UserId) -> DomainResult<Vec<Category>> {
        self.read("store.categories.list.failed", move |connection| {
            let mut categories: Vec<Category> = records::all(connection, user)?;
            categories.sort_by_key(|category| (category.name.to_lowercase(), category.id));
            Ok(categories)
        })
        .await
    }

    async fn insert_categories(&self, categories: &[Category]) -> DomainResult<()> {
        let categories = categories.to_vec();
        self.write("store.categories.insert.failed", move |connection| {
            for category in &categories {
                insert_category(connection, category)?;
            }
            Ok(())
        })
        .await
    }

    async fn update_category(&self, category: &Category) -> DomainResult<()> {
        let category = category.clone();
        self.write("store.categories.update.failed", move |connection| {
            check_category(connection, &category)?;
            records::replace(connection, &category)
        })
        .await
    }

    async fn delete_category(&self, _: UserId, id: Uuid) -> DomainResult<bool> {
        self.write("store.categories.delete.failed", move |connection| {
            records::delete(connection, Kind::Category, id)
        })
        .await
    }

    async fn tags(&self, user: UserId) -> DomainResult<Vec<Tag>> {
        self.read("store.tags.list.failed", move |connection| {
            let mut tags: Vec<Tag> = records::all(connection, user)?;
            tags.sort_by_key(|tag| tag.name.to_lowercase());
            Ok(tags)
        })
        .await
    }

    async fn insert_tag(&self, tag: &Tag) -> DomainResult<()> {
        let tag = tag.clone();
        self.write("store.tags.insert.failed", move |connection| {
            insert_tag(connection, &tag)
        })
        .await
    }

    async fn update_tag(&self, tag: &Tag) -> DomainResult<()> {
        let tag = tag.clone();
        self.write("store.tags.update.failed", move |connection| {
            check_tag(connection, &tag)?;
            records::replace(connection, &tag)
        })
        .await
    }

    async fn delete_tag(&self, _: UserId, id: Uuid) -> DomainResult<bool> {
        self.write("store.tags.delete.failed", move |connection| {
            records::delete(connection, Kind::Tag, id)
        })
        .await
    }
}

pub fn insert_category(connection: &Connection, category: &Category) -> StoreResult<()> {
    check_category(connection, category)?;
    if let Some(parent) = category.parent_id {
        records::find(connection, Kind::Category, parent)?.ok_or_else(stale)?;
    }
    records::put(connection, category)?;
    Ok(())
}

pub fn insert_tag(connection: &Connection, tag: &Tag) -> StoreResult<()> {
    check_tag(connection, tag)?;
    records::put(connection, tag)?;
    Ok(())
}

fn check_category(connection: &Connection, category: &Category) -> StoreResult<()> {
    let categories: Vec<Category> = records::all(connection, category.user_id)?;
    let siblings = categories
        .iter()
        .filter(|known| known.id != category.id && known.parent_id == category.parent_id);
    check_name(&category.name, siblings.map(|known| known.name.as_str()))
}

fn check_tag(connection: &Connection, tag: &Tag) -> StoreResult<()> {
    let tags: Vec<Tag> = records::all(connection, tag.user_id)?;
    let others = tags.iter().filter(|known| known.id != tag.id);
    check_name(&tag.name, others.map(|known| known.name.as_str()))
}

fn check_name<'a>(name: &str, mut others: impl Iterator<Item = &'a str>) -> StoreResult<()> {
    let name = name.to_lowercase();
    if others.any(|other| other.to_lowercase() == name) {
        let error = DomainError::business_rule("That name is already in use.", "NAME_TAKEN");
        return Err(StoreError::Domain(error));
    }
    Ok(())
}
