use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domains::accounts::entities::Account;
use crate::domains::ledger::entities::{Transaction, TransactionImport};
use crate::domains::rules::entities::{Rule, RuleGroup};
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
}

/// The records of a backup do not fit together.
pub fn damaged() -> DomainError {
    DomainError::validation("This backup is damaged.").with_field("file")
}
