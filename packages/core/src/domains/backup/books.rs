use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::domains::accounts::entities::Account;
use crate::domains::ledger::entities::{Transaction, TransactionImport};
use crate::domains::rules::entities::{Action, Condition, Rule, RuleGroup, Trigger};
use crate::domains::statements::entities::{FileFormat, Statement};
use crate::domains::taxonomy::entities::{Category, Tag};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

/// Every record of an owner, except the content of the statement files. The passwords of mail
/// sources are not among them: a backup must not show what the API never does.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Books {
    pub accounts: Vec<Account>,
    /// Parents come before their children.
    pub categories: Vec<Category>,
    pub tags: Vec<Tag>,
    pub rule_groups: Vec<RuleGroup>,
    pub rules: Vec<Rule>,
    pub imports: Vec<TransactionImport>,
    pub transactions: Vec<Transaction>,
    pub statements: Vec<Statement>,
    pub settings: Option<Map<String, Value>>,
}

impl Books {
    pub fn owned_by(mut self, user: UserId) -> Self {
        let owners = (self.accounts.iter_mut().map(|item| &mut item.user_id))
            .chain(self.categories.iter_mut().map(|item| &mut item.user_id))
            .chain(self.tags.iter_mut().map(|item| &mut item.user_id))
            .chain(self.rule_groups.iter_mut().map(|item| &mut item.user_id))
            .chain(self.rules.iter_mut().map(|item| &mut item.user_id))
            .chain(self.imports.iter_mut().map(|item| &mut item.user_id))
            .chain(self.transactions.iter_mut().map(|item| &mut item.user_id))
            .chain(self.statements.iter_mut().map(|item| &mut item.user_id));
        for owner in owners {
            *owner = user;
        }
        self
    }

    /// The database checks how the records fit together, but not what a transaction may say.
    pub fn checked(mut self) -> DomainResult<Self> {
        for transaction in &mut self.transactions {
            transaction.values = transaction.values.clone().checked()?;
        }
        self.categories
            .sort_by_key(|category| category.parent_id.is_some());
        Ok(self)
    }

    pub fn files(&self) -> impl Iterator<Item = (&Statement, FileFormat)> {
        self.statements.iter().flat_map(|statement| {
            let files = statement.files.iter();
            files.map(move |file| (statement, file.format))
        })
    }

    /// Moves an internally restored snapshot away from IDs already used by another owner.
    pub(crate) fn renew_ids(&mut self) {
        let mut ids = HashMap::new();
        let originals = self
            .accounts
            .iter_mut()
            .map(|item| &mut item.id)
            .chain(self.categories.iter_mut().map(|item| &mut item.id))
            .chain(self.tags.iter_mut().map(|item| &mut item.id))
            .chain(self.rule_groups.iter_mut().map(|item| &mut item.id))
            .chain(self.rules.iter_mut().map(|item| &mut item.id))
            .chain(self.imports.iter_mut().map(|item| &mut item.id))
            .chain(self.transactions.iter_mut().map(|item| &mut item.id))
            .chain(self.statements.iter_mut().map(|item| &mut item.id));
        for id in originals {
            *id = *ids.entry(*id).or_insert_with(Uuid::now_v7);
        }
        let replace = |id: &mut Uuid| {
            if let Some(new) = ids.get(id) {
                *id = *new;
            }
        };
        for category in &mut self.categories {
            category.parent_id.iter_mut().for_each(replace);
        }
        for import in &mut self.imports {
            replace(&mut import.account_id);
        }
        for item in &mut self.transactions {
            item.import_id.iter_mut().for_each(replace);
            let values = &mut item.values;
            replace(&mut values.source_account_id);
            replace(&mut values.destination_account_id);
            values.category_id.iter_mut().for_each(replace);
            values.subcategory_id.iter_mut().for_each(replace);
            values.tag_ids.iter_mut().for_each(replace);
        }
        for statement in &mut self.statements {
            replace(&mut statement.account_id);
            statement.import_id.iter_mut().for_each(replace);
        }
        for rule in &mut self.rules {
            replace(&mut rule.group_id);
            renew_condition(&mut rule.values.when, &replace);
            for action in &mut rule.values.actions {
                match action {
                    Action::SetCategory {
                        category_id,
                        subcategory_id,
                    } => {
                        replace(category_id);
                        subcategory_id.iter_mut().for_each(replace);
                    }
                    Action::AddTag { tag_id } | Action::RemoveTag { tag_id } => replace(tag_id),
                    Action::SetTags { tag_ids } => tag_ids.iter_mut().for_each(replace),
                    Action::SetSourceAccount { account_id }
                    | Action::SetDestinationAccount { account_id } => replace(account_id),
                    _ => {}
                }
            }
        }
    }
}

fn renew_condition(condition: &mut Condition, replace: &impl Fn(&mut Uuid)) {
    match condition {
        Condition::Group(_, children) => {
            for child in children {
                renew_condition(child, replace);
            }
        }
        Condition::Trigger(trigger) => match trigger.as_mut() {
            Trigger::SourceAccountIs { account_id }
            | Trigger::SourceAccountIsNot { account_id }
            | Trigger::DestinationAccountIs { account_id }
            | Trigger::DestinationAccountIsNot { account_id }
            | Trigger::EitherAccountIs { account_id }
            | Trigger::EitherAccountIsNot { account_id } => replace(account_id),
            Trigger::CategoryIs { category_id } | Trigger::CategoryIsNot { category_id } => {
                replace(category_id);
            }
            Trigger::SubcategoryIs { subcategory_id }
            | Trigger::SubcategoryIsNot { subcategory_id } => replace(subcategory_id),
            Trigger::TagIs { tag_id } | Trigger::TagIsNot { tag_id } => replace(tag_id),
            Trigger::ImportIdIs { import_id } => replace(import_id),
            _ => {}
        },
    }
}

/// The records of a backup do not fit together.
pub fn damaged() -> DomainError {
    DomainError::validation("This backup is damaged.").with_field("file")
}
