use async_trait::async_trait;
use jiff_sqlx::{Timestamp, ToSqlx};
use networthdb_core::domains::rules::entities::{
    Condition, Rule, RuleGroup, RuleGroupInput, RuleInput, parse_actions,
};
use networthdb_core::domains::rules::repositories::RuleRepository;
use networthdb_core::{DomainError, DomainResult, UserId};
use serde_json::{Value, json};
use sqlx::{FromRow, PgExecutor};
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::failed;

#[derive(Clone)]
pub struct SqlxRuleRepository {
    pool: DbPool,
}

#[derive(FromRow)]
pub(super) struct GroupRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    sort_order: i32,
    id: Uuid,
    active: bool,
    title: String,
    description: Option<String>,
}

#[derive(FromRow)]
pub(super) struct RuleRow {
    created_at: Timestamp,
    updated_at: Timestamp,
    sort_order: i32,
    id: Uuid,
    group_id: Uuid,
    active: bool,
    stop_processing: bool,
    run_on_create: bool,
    title: String,
    description: Option<String>,
    condition: Value,
    actions: Value,
}

impl GroupRow {
    pub(super) fn group(self, user: UserId) -> RuleGroup {
        RuleGroup {
            id: self.id,
            user_id: user,
            values: RuleGroupInput {
                title: self.title,
                description: self.description,
                sort_order: self.sort_order,
                active: self.active,
            },
            created_at: self.created_at.to_jiff(),
            updated_at: self.updated_at.to_jiff(),
        }
    }
}

impl RuleRow {
    pub(super) fn rule(self, user: UserId) -> DomainResult<Rule> {
        let unreadable = |error| DomainError::internal("database.rules.read.failed", error);
        Ok(Rule {
            id: self.id,
            user_id: user,
            group_id: self.group_id,
            values: RuleInput {
                title: self.title,
                description: self.description,
                sort_order: self.sort_order,
                active: self.active,
                stop_processing: self.stop_processing,
                run_on_create: self.run_on_create,
                when: Condition::parse(&self.condition).map_err(unreadable)?,
                actions: parse_actions(&self.actions).map_err(unreadable)?,
            },
            created_at: self.created_at.to_jiff(),
            updated_at: self.updated_at.to_jiff(),
        })
    }
}

impl SqlxRuleRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RuleRepository for SqlxRuleRepository {
    async fn groups(&self, user: UserId) -> DomainResult<Vec<RuleGroup>> {
        let rows: Vec<GroupRow> = sqlx::query_as(
            "SELECT * FROM rule_groups WHERE user_id = $1 ORDER BY sort_order, created_at, id",
        )
        .bind(user.uuid())
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.rule-groups.list.failed"))?;
        Ok(rows.into_iter().map(|row| row.group(user)).collect())
    }

    async fn insert_group(&self, group: &RuleGroup) -> DomainResult<()> {
        insert_group(&self.pool, group)
            .await
            .map_err(failed("database.rule-groups.insert.failed"))
    }

    async fn update_group(&self, group: &RuleGroup) -> DomainResult<()> {
        sqlx::query(
            "UPDATE rule_groups SET updated_at = $1, sort_order = $2, active = $5, title = $6,
               description = $7
             WHERE id = $3 AND user_id = $4",
        )
        .bind(group.updated_at.to_sqlx())
        .bind(group.values.sort_order)
        .bind(group.id)
        .bind(group.user_id.uuid())
        .bind(group.values.active)
        .bind(&group.values.title)
        .bind(&group.values.description)
        .execute(&self.pool)
        .await
        .map_err(failed("database.rule-groups.update.failed"))?;
        Ok(())
    }

    async fn delete_group(&self, user: UserId, id: Uuid) -> DomainResult<bool> {
        let result = sqlx::query("DELETE FROM rule_groups WHERE user_id = $1 AND id = $2")
            .bind(user.uuid())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(failed("database.rule-groups.delete.failed"))?;
        Ok(result.rows_affected() > 0)
    }

    async fn rules(&self, user: UserId) -> DomainResult<Vec<Rule>> {
        let rows: Vec<RuleRow> = sqlx::query_as(
            "SELECT * FROM rules WHERE user_id = $1 ORDER BY sort_order, created_at, id",
        )
        .bind(user.uuid())
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.rules.list.failed"))?;
        rows.into_iter().map(|row| row.rule(user)).collect()
    }

    async fn insert_rule(&self, rule: &Rule) -> DomainResult<()> {
        insert_rule(&self.pool, rule)
            .await
            .map_err(failed("database.rules.insert.failed"))
    }

    async fn update_rule(&self, rule: &Rule) -> DomainResult<()> {
        let values = &rule.values;
        sqlx::query(
            "UPDATE rules SET updated_at = $1, sort_order = $2, active = $5, stop_processing = $6,
               run_on_create = $7, title = $8, description = $9, condition = $10, actions = $11
             WHERE id = $3 AND user_id = $4",
        )
        .bind(rule.updated_at.to_sqlx())
        .bind(values.sort_order)
        .bind(rule.id)
        .bind(rule.user_id.uuid())
        .bind(values.active)
        .bind(values.stop_processing)
        .bind(values.run_on_create)
        .bind(&values.title)
        .bind(&values.description)
        .bind(values.when.to_json())
        .bind(json!(values.actions))
        .execute(&self.pool)
        .await
        .map_err(failed("database.rules.update.failed"))?;
        Ok(())
    }

    async fn delete_rule(&self, user: UserId, id: Uuid) -> DomainResult<bool> {
        let result = sqlx::query("DELETE FROM rules WHERE user_id = $1 AND id = $2")
            .bind(user.uuid())
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(failed("database.rules.delete.failed"))?;
        Ok(result.rows_affected() > 0)
    }
}

pub(super) async fn insert_group(
    executor: impl PgExecutor<'_>,
    group: &RuleGroup,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO rule_groups (created_at, updated_at, sort_order, id, user_id, active,
           title, description)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(group.created_at.to_sqlx())
    .bind(group.updated_at.to_sqlx())
    .bind(group.values.sort_order)
    .bind(group.id)
    .bind(group.user_id.uuid())
    .bind(group.values.active)
    .bind(&group.values.title)
    .bind(&group.values.description)
    .execute(executor)
    .await?;
    Ok(())
}

pub(super) async fn insert_rule(executor: impl PgExecutor<'_>, rule: &Rule) -> sqlx::Result<()> {
    let values = &rule.values;
    sqlx::query(
        "INSERT INTO rules (created_at, updated_at, sort_order, id, user_id, group_id, active,
           stop_processing, run_on_create, title, description, condition, actions)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(rule.created_at.to_sqlx())
    .bind(rule.updated_at.to_sqlx())
    .bind(values.sort_order)
    .bind(rule.id)
    .bind(rule.user_id.uuid())
    .bind(rule.group_id)
    .bind(values.active)
    .bind(values.stop_processing)
    .bind(values.run_on_create)
    .bind(&values.title)
    .bind(&values.description)
    .bind(values.when.to_json())
    .bind(json!(values.actions))
    .execute(executor)
    .await?;
    Ok(())
}
