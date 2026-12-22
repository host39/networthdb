//! Writes the books of one user through the repositories the server uses, and reads them back.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jiff::civil::Date;
use networthdb_core::domains::accounts::entities::Account;
use networthdb_core::domains::accounts::repositories::AccountRepository;
use networthdb_core::domains::ledger::entities::Transaction;
use networthdb_core::domains::ledger::repositories::{
    LedgerChange, LedgerRepository, TransactionFilter,
};
use networthdb_core::domains::rules::repositories::RuleRepository;
use networthdb_core::domains::settings::SettingsRepository;
use networthdb_core::domains::statements::repositories::StatementRepository;
use networthdb_core::domains::taxonomy::repositories::TaxonomyRepository;
use networthdb_core::{BoxError, SecretBox, UserId};
use networthdb_database::DbPool;
use networthdb_database::repositories::{
    SqlxAccountRepository, SqlxLedgerRepository, SqlxRuleRepository, SqlxSettingsRepository,
    SqlxStatementRepository, SqlxTaxonomyRepository,
};
use uuid::Uuid;

use crate::source::Books;
use crate::vault::OldStatement;

const BATCH: usize = 5000;

pub struct Target {
    accounts: SqlxAccountRepository,
    ledger: SqlxLedgerRepository,
    rules: SqlxRuleRepository,
    settings: SqlxSettingsRepository,
    statements: SqlxStatementRepository,
    taxonomy: SqlxTaxonomyRepository,
}

impl Target {
    pub fn new(pool: &DbPool, secrets: Arc<dyn SecretBox>) -> Self {
        Self {
            accounts: SqlxAccountRepository::new(pool.clone(), secrets.clone()),
            ledger: SqlxLedgerRepository::new(pool.clone()),
            rules: SqlxRuleRepository::new(pool.clone()),
            settings: SqlxSettingsRepository::new(pool.clone()),
            statements: SqlxStatementRepository::new(pool.clone(), secrets),
            taxonomy: SqlxTaxonomyRepository::new(pool.clone()),
        }
    }

    /// The system accounts do not count: the server adds them by itself.
    pub async fn has_data(&self, user: UserId) -> Result<bool, BoxError> {
        let accounts = self.accounts.list(user).await?;
        Ok(accounts
            .iter()
            .any(|account| !account.account_type.is_system())
            || !self.taxonomy.categories(user).await?.is_empty()
            || !self.taxonomy.tags(user).await?.is_empty()
            || !self.rules.groups(user).await?.is_empty())
    }

    /// Transactions, imports and statements go with their accounts.
    pub async fn clear(&self, user: UserId) -> Result<(), BoxError> {
        for account in self.accounts.list(user).await? {
            self.accounts.delete(user, account.id).await?;
        }
        for category in self.taxonomy.categories(user).await? {
            self.taxonomy.delete_category(user, category.id).await?;
        }
        for tag in self.taxonomy.tags(user).await? {
            self.taxonomy.delete_tag(user, tag.id).await?;
        }
        for group in self.rules.groups(user).await? {
            self.rules.delete_group(user, group.id).await?;
        }
        Ok(())
    }

    pub async fn write(&self, user: UserId, books: &Books) -> Result<(), BoxError> {
        for account in &books.accounts {
            self.accounts.insert(account).await?;
        }
        self.taxonomy.insert_categories(&books.categories).await?;
        for tag in &books.tags {
            self.taxonomy.insert_tag(tag).await?;
        }
        for import in &books.imports {
            self.ledger.insert_import(import).await?;
        }
        for transactions in books.transactions.chunks(BATCH) {
            let change = LedgerChange {
                insert: transactions.to_vec(),
                ..LedgerChange::default()
            };
            self.ledger.apply(user, change).await?;
        }
        for group in &books.rule_groups {
            self.rules.insert_group(group).await?;
        }
        for rule in &books.rules {
            self.rules.insert_rule(rule).await?;
        }
        if let Some(settings) = &books.settings {
            self.settings.put(user, settings).await?;
        }
        Ok(())
    }

    pub async fn write_statement(&self, old: &OldStatement) -> Result<(), BoxError> {
        for (format, content) in &old.files {
            self.statements
                .add_file(&old.statement, *format, content)
                .await?;
        }
        Ok(())
    }

    /// What the server reads now and the source did not have, or the other way round. Names rows,
    /// never amounts.
    pub async fn differences(&self, user: UserId, books: &Books) -> Result<Vec<String>, BoxError> {
        let mut found = Vec::new();
        let mut compare = |what: &str, same: bool| {
            if !same {
                found.push(format!("{what} differ from the source"));
            }
        };
        let accounts = self.accounts.list(user).await?;
        compare(
            "accounts",
            by_id(accounts, |item| item.id) == books.accounts,
        );
        let categories = by_id(self.taxonomy.categories(user).await?, |item| item.id);
        let expected = by_id(books.categories.clone(), |item| item.id);
        compare("categories", categories == expected);
        let tags = self.taxonomy.tags(user).await?;
        compare("tags", by_id(tags, |item| item.id) == books.tags);
        let groups = self.rules.groups(user).await?;
        compare(
            "rule groups",
            by_id(groups, |item| item.id) == books.rule_groups,
        );
        let rules = self.rules.rules(user).await?;
        compare("rules", by_id(rules, |item| item.id) == books.rules);
        let filter = TransactionFilter::default();
        let transactions = self.ledger.list(user, &filter, None).await?.items;
        let transactions = by_id(transactions, |item| item.id);
        compare("transactions", transactions == books.transactions);
        for import in &books.imports {
            let stored = self.ledger.find_import(user, import.id).await?;
            compare("transaction imports", stored.as_ref() == Some(import));
        }
        let settings = self.settings.get(user).await?;
        compare("settings", settings == books.settings);
        found.dedup();
        found.extend(self.balance_differences(user, books).await?);
        Ok(found)
    }

    /// Compares the balances of the server with the sums of the source, and with what the Node
    /// version stored for the end of each month.
    async fn balance_differences(
        &self,
        user: UserId,
        books: &Books,
    ) -> Result<Vec<String>, BoxError> {
        let mut found = Vec::new();
        let balances = self.ledger.balances(user, Date::MAX).await?;
        let sums = sums(&books.transactions);
        for Account { id, .. } in &books.accounts {
            if balances.get(id).unwrap_or(&0) != sums.get(id).unwrap_or(&0) {
                found.push(format!("the balance of account {id} differs"));
            }
        }
        for month in books.month_ends.chunk_by(|a, b| a.date() == b.date()) {
            let on = month[0].date();
            let balances = self.ledger.balances(user, on).await?;
            for end in month {
                if balances.get(&end.account_id).unwrap_or(&0) != &end.amount_closing {
                    found.push(format!(
                        "the balance of account {} on {on} differs from the monthly summary",
                        end.account_id
                    ));
                }
            }
        }
        Ok(found)
    }

    /// How many statements and files the server lists for `accounts`.
    pub async fn statement_counts(
        &self,
        user: UserId,
        accounts: &[Account],
    ) -> Result<(usize, usize), BoxError> {
        let mut counts = (0, 0);
        for account in accounts {
            for statement in self.statements.list(user, account.id).await? {
                counts.0 += 1;
                counts.1 += statement.files.len();
            }
        }
        Ok(counts)
    }
}

/// Import ids that a statement can refer to.
pub fn import_ids(books: &Books) -> HashSet<Uuid> {
    books.imports.iter().map(|import| import.id).collect()
}

fn sums(transactions: &[Transaction]) -> HashMap<Uuid, i64> {
    let mut sums = HashMap::new();
    for Transaction { values, .. } in transactions {
        *sums.entry(values.source_account_id).or_default() -= values.amount;
        *sums.entry(values.destination_account_id).or_default() += values.amount;
    }
    sums
}

fn by_id<T>(mut items: Vec<T>, id: impl Fn(&T) -> Uuid) -> Vec<T> {
    items.sort_by_key(id);
    items
}
