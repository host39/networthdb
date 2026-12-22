use async_trait::async_trait;
use networthdb_core::domains::rules::entities::{Rule, RuleGroup};
use networthdb_core::domains::rules::repositories::RuleRepository;
use networthdb_core::{DomainResult, UserId};
use rusqlite::Connection;
use uuid::Uuid;

use crate::store::Store;
use crate::store::error::{StoreResult, stale};
use crate::store::records::{self, Kind};

#[async_trait]
impl RuleRepository for Store {
    async fn groups(&self, user: UserId) -> DomainResult<Vec<RuleGroup>> {
        self.read("store.rule-groups.list.failed", move |connection| {
            let mut groups: Vec<RuleGroup> = records::all(connection, user)?;
            groups.sort_by_key(|group| group.values.sort_order);
            Ok(groups)
        })
        .await
    }

    async fn insert_group(&self, group: &RuleGroup) -> DomainResult<()> {
        let group = group.clone();
        self.write("store.rule-groups.insert.failed", move |connection| {
            records::put(connection, &group)?;
            Ok(())
        })
        .await
    }

    async fn update_group(&self, group: &RuleGroup) -> DomainResult<()> {
        let group = group.clone();
        self.write("store.rule-groups.update.failed", move |connection| {
            records::replace(connection, &group)
        })
        .await
    }

    async fn delete_group(&self, _: UserId, id: Uuid) -> DomainResult<bool> {
        self.write("store.rule-groups.delete.failed", move |connection| {
            records::delete(connection, Kind::RuleGroup, id)
        })
        .await
    }

    async fn rules(&self, user: UserId) -> DomainResult<Vec<Rule>> {
        self.read("store.rules.list.failed", move |connection| {
            let mut rules: Vec<Rule> = records::all(connection, user)?;
            rules.sort_by_key(|rule| rule.values.sort_order);
            Ok(rules)
        })
        .await
    }

    async fn insert_rule(&self, rule: &Rule) -> DomainResult<()> {
        let rule = rule.clone();
        self.write("store.rules.insert.failed", move |connection| {
            insert_rule(connection, &rule)
        })
        .await
    }

    async fn update_rule(&self, rule: &Rule) -> DomainResult<()> {
        let rule = rule.clone();
        self.write("store.rules.update.failed", move |connection| {
            records::replace(connection, &rule)
        })
        .await
    }

    async fn delete_rule(&self, _: UserId, id: Uuid) -> DomainResult<bool> {
        self.write("store.rules.delete.failed", move |connection| {
            records::delete(connection, Kind::Rule, id)
        })
        .await
    }
}

pub fn insert_rule(connection: &Connection, rule: &Rule) -> StoreResult<()> {
    records::find(connection, Kind::RuleGroup, rule.group_id)?.ok_or_else(stale)?;
    records::put(connection, rule)?;
    Ok(())
}
