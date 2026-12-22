use async_trait::async_trait;
use jiff_sqlx::{Timestamp, ToSqlx};
use networthdb_core::domains::taxonomy::entities::{Category, Tag};
use networthdb_core::domains::taxonomy::repositories::TaxonomyRepository;
use networthdb_core::{DomainError, DomainResult, UserId};
use sqlx::FromRow;
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::failed;

#[derive(Clone)]
pub struct SqlxTaxonomyRepository {
    pool: DbPool,
}

#[derive(FromRow)]
struct CategoryRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
}

#[derive(FromRow)]
struct TagRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    id: Uuid,
    name: String,
}

impl SqlxTaxonomyRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TaxonomyRepository for SqlxTaxonomyRepository {
    async fn categories(&self, user: UserId) -> DomainResult<Vec<Category>> {
        let rows: Vec<CategoryRow> =
            sqlx::query_as("SELECT * FROM categories WHERE user_id = $1 ORDER BY lower(name), id")
                .bind(user.uuid())
                .fetch_all(&self.pool)
                .await
                .map_err(failed("database.categories.list.failed"))?;
        Ok(rows
            .into_iter()
            .map(|row| Category {
                id: row.id,
                user_id: user,
                parent_id: row.parent_id,
                name: row.name,
                created_at: row.created_at.to_jiff(),
                updated_at: row.updated_at.to_jiff(),
            })
            .collect())
    }

    async fn insert_categories(&self, categories: &[Category]) -> DomainResult<()> {
        let key = "database.categories.insert.failed";
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        for category in categories {
            sqlx::query(
                "INSERT INTO categories (created_at, updated_at, id, user_id, parent_id, name)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(category.created_at.to_sqlx())
            .bind(category.updated_at.to_sqlx())
            .bind(category.id)
            .bind(category.user_id.uuid())
            .bind(category.parent_id)
            .bind(&category.name)
            .execute(&mut *transaction)
            .await
            .map_err(name_failed(key))?;
        }
        transaction.commit().await.map_err(failed(key))
    }

    async fn update_category(&self, category: &Category) -> DomainResult<()> {
        sqlx::query(
            "UPDATE categories SET updated_at = $1, name = $2 WHERE user_id = $3 AND id = $4",
        )
        .bind(category.updated_at.to_sqlx())
        .bind(&category.name)
        .bind(category.user_id.uuid())
        .bind(category.id)
        .execute(&self.pool)
        .await
        .map_err(name_failed("database.categories.update.failed"))?;
        Ok(())
    }

    async fn delete_category(&self, user: UserId, id: Uuid) -> DomainResult<bool> {
        let key = "database.categories.delete.failed";
        let mut transaction = self.pool.begin().await.map_err(failed(key))?;
        sqlx::query(
            "UPDATE transactions SET subcategory_id = NULL,
               category_id = CASE WHEN category_id = $2 THEN NULL ELSE category_id END
             WHERE user_id = $1 AND (category_id = $2 OR subcategory_id = $2)",
        )
        .bind(user.uuid())
        .bind(id)
        .execute(&mut *transaction)
        .await
        .map_err(failed(key))?;
        let result = sqlx::query("DELETE FROM categories WHERE user_id = $1 AND id = $2")
            .bind(user.uuid())
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(failed(key))?;
        transaction.commit().await.map_err(failed(key))?;
        Ok(result.rows_affected() > 0)
    }

    async fn tags(&self, user: UserId) -> DomainResult<Vec<Tag>> {
        let rows: Vec<TagRow> =
            sqlx::query_as("SELECT * FROM tags WHERE user_id = $1 ORDER BY lower(name)")
                .bind(user.uuid())
                .fetch_all(&self.pool)
                .await
                .map_err(failed("database.tags.list.failed"))?;
        Ok(rows
            .into_iter()
            .map(|row| Tag {
                id: row.id,
                user_id: user,
                name: row.name,
                created_at: row.created_at.to_jiff(),
                updated_at: row.updated_at.to_jiff(),
            })
            .collect())
    }

    async fn insert_tag(&self, tag: &Tag) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO tags (created_at, updated_at, id, user_id, name)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(tag.created_at.to_sqlx())
        .bind(tag.updated_at.to_sqlx())
        .bind(tag.id)
        .bind(tag.user_id.uuid())
        .bind(&tag.name)
        .execute(&self.pool)
        .await
        .map_err(name_failed("database.tags.insert.failed"))?;
        Ok(())
    }

    async fn update_tag(&self, tag: &Tag) -> DomainResult<()> {
        sqlx::query("UPDATE tags SET updated_at = $1, name = $2 WHERE user_id = $3 AND id = $4")
            .bind(tag.updated_at.to_sqlx())
            .bind(&tag.name)
            .bind(tag.user_id.uuid())
            .bind(tag.id)
            .execute(&self.pool)
            .await
            .map_err(name_failed("database.tags.update.failed"))?;
        Ok(())
    }

    async fn delete_tag(&self, user: UserId, id: Uuid) -> DomainResult<bool> {
        let result = sqlx::query("DELETE FROM tags WHERE user_id = $1 AND id = $2")
            .bind(user.uuid())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(failed("database.tags.delete.failed"))?;
        Ok(result.rows_affected() > 0)
    }
}

fn name_failed(key: &'static str) -> impl Fn(sqlx::Error) -> DomainError {
    move |error| match error.as_database_error() {
        Some(database) if database.is_unique_violation() => {
            DomainError::business_rule("That name is already in use.", "NAME_TAKEN")
        }
        _ => failed(key)(error),
    }
}
