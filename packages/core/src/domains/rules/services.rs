use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::services::AccountService;
use crate::domains::ledger::entities::{Transaction, TransactionInput};
use crate::domains::ledger::repositories::{LedgerChange, LedgerRepository, TransactionFilter};
use crate::domains::ledger::services::check_pair;
use crate::domains::rules::engine::{RuleContext, RuleSet};
use crate::domains::rules::entities::{
    Action, Condition, Rule, RuleGroup, RuleGroupInput, RuleInput,
};
use crate::domains::rules::repositories::RuleRepository;
use crate::domains::taxonomy::services::TaxonomyService;
use crate::ports::clock::Clock;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

const MAX_GROUPS: usize = 50;
const MAX_RULES_PER_GROUP: usize = 50;

/// What the owner applies: one rule even while it is off, or the active rules of a group.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleScope {
    Rule(Uuid),
    Group(Uuid),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ApplyReport {
    pub matched: usize,
    pub mutated: usize,
    pub deleted: usize,
    pub skipped: usize,
    /// Accounts of the transactions that a rule matched.
    pub account_ids: Vec<Uuid>,
    pub earliest_date: Option<Date>,
    /// Each distinct warning once.
    pub warnings: Vec<&'static str>,
    pub dry_run: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuleTest {
    pub matched: bool,
    pub actions: Vec<Action>,
    pub warnings: Vec<&'static str>,
}

pub struct RuleEvaluation {
    rules: RuleSet,
    context: RuleContext,
    transactions: Vec<Transaction>,
    now: Timestamp,
    dry_run: bool,
}

impl RuleEvaluation {
    pub fn run(self, stopped: impl Fn() -> bool) -> DomainResult<(ApplyReport, LedgerChange)> {
        let Self {
            rules,
            context,
            transactions,
            now,
            dry_run,
        } = self;
        let timed_out =
            || DomainError::business_rule("Applying these rules took too long.", "RULES_TIMEOUT");
        let mut report = ApplyReport {
            dry_run,
            ..ApplyReport::default()
        };
        let mut change = LedgerChange::default();
        for transaction in transactions {
            if stopped() {
                return Err(timed_out());
            }
            let seen = transaction.updated_at;
            let before = transaction.values.clone();
            let mut walked = rules.walk(transaction, &context);
            for warning in walked.warnings {
                push_new(&mut report.warnings, warning);
            }
            if !walked.matched {
                report.skipped += 1;
                continue;
            }
            report.matched += 1;
            let after = &walked.transaction.values;
            for id in [
                before.source_account_id,
                before.destination_account_id,
                after.source_account_id,
                after.destination_account_id,
            ] {
                push_new(&mut report.account_ids, id);
            }
            report.earliest_date = report
                .earliest_date
                .map_or(Some(before.date), |date| Some(date.min(before.date)));
            if walked.deleted {
                report.deleted += 1;
                change.delete.push((walked.transaction.id, seen));
            } else if before != *after {
                report.mutated += 1;
                walked.transaction.updated_at = Transaction::next_update(seen, now);
                change.update.push((walked.transaction, seen));
            }
        }
        if stopped() {
            return Err(timed_out());
        }
        Ok((report, change))
    }
}

#[derive(Clone)]
pub struct RuleService {
    rules: Arc<dyn RuleRepository>,
    ledger: Arc<dyn LedgerRepository>,
    accounts: AccountService,
    taxonomy: TaxonomyService,
    clock: Arc<dyn Clock>,
}

impl RuleService {
    pub fn new(
        rules: Arc<dyn RuleRepository>,
        ledger: Arc<dyn LedgerRepository>,
        accounts: AccountService,
        taxonomy: TaxonomyService,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            rules,
            ledger,
            accounts,
            taxonomy,
            clock,
        }
    }

    pub async fn groups(&self, user: UserId) -> DomainResult<Vec<RuleGroup>> {
        self.rules.groups(user).await
    }

    pub async fn group(&self, user: UserId, id: Uuid) -> DomainResult<RuleGroup> {
        let groups = self.rules.groups(user).await?;
        groups
            .into_iter()
            .find(|group| group.id == id)
            .ok_or_else(|| missing_group(id))
    }

    pub async fn create_group(
        &self,
        user: UserId,
        input: RuleGroupInput,
    ) -> DomainResult<RuleGroup> {
        if self.rules.groups(user).await?.len() >= MAX_GROUPS {
            return Err(DomainError::validation("Rule group limit reached.")
                .with_context("max", MAX_GROUPS));
        }
        let group = RuleGroup::new(user, input, self.clock.now())?;
        self.rules.insert_group(&group).await?;
        Ok(group)
    }

    pub async fn update_group(
        &self,
        user: UserId,
        id: Uuid,
        change: impl FnOnce(&mut RuleGroupInput) + Send,
    ) -> DomainResult<RuleGroup> {
        let group = self.group(user, id).await?;
        let mut values = group.values.clone();
        change(&mut values);
        let group = group.updated(values, self.clock.now())?;
        self.rules.update_group(&group).await?;
        Ok(group)
    }

    pub async fn delete_group(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        if self.rules.delete_group(user, id).await? {
            Ok(())
        } else {
            Err(missing_group(id))
        }
    }

    pub async fn rules(&self, user: UserId, group: Uuid) -> DomainResult<Vec<Rule>> {
        self.group(user, group).await?;
        let mut rules = self.rules.rules(user).await?;
        rules.retain(|rule| rule.group_id == group);
        Ok(rules)
    }

    pub async fn rule(&self, user: UserId, id: Uuid) -> DomainResult<Rule> {
        let rules = self.rules.rules(user).await?;
        rules
            .into_iter()
            .find(|rule| rule.id == id)
            .ok_or_else(|| missing_rule(id))
    }

    pub async fn create_rule(
        &self,
        user: UserId,
        group: Uuid,
        input: RuleInput,
    ) -> DomainResult<Rule> {
        if self.rules(user, group).await?.len() >= MAX_RULES_PER_GROUP {
            return Err(DomainError::validation("Rule limit reached.")
                .with_context("max", MAX_RULES_PER_GROUP));
        }
        let rule = Rule::new(user, group, input, self.clock.now())?;
        self.rules.insert_rule(&rule).await?;
        Ok(rule)
    }

    pub async fn update_rule(
        &self,
        user: UserId,
        id: Uuid,
        change: impl FnOnce(&mut RuleInput) + Send,
    ) -> DomainResult<Rule> {
        let rule = self.rule(user, id).await?;
        let mut values = rule.values.clone();
        change(&mut values);
        let rule = rule.updated(values, self.clock.now())?;
        self.rules.update_rule(&rule).await?;
        Ok(rule)
    }

    pub async fn delete_rule(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        if self.rules.delete_rule(user, id).await? {
            Ok(())
        } else {
            Err(missing_rule(id))
        }
    }

    /// Runs the rules over the transactions that `filter` keeps. A dry run changes nothing.
    pub async fn apply(
        &self,
        user: UserId,
        scope: RuleScope,
        filter: &TransactionFilter,
        dry_run: bool,
        evaluate: impl AsyncFnOnce(RuleEvaluation) -> DomainResult<(ApplyReport, LedgerChange)>,
    ) -> DomainResult<ApplyReport> {
        let rules = self.scoped_rules(user, scope).await?;
        let context = self.context(user).await?;
        let transactions = self.ledger.list(user, filter, None).await?.items;
        let now = self.clock.now();

        let (report, change) = evaluate(RuleEvaluation {
            rules,
            context,
            transactions,
            now,
            dry_run,
        })
        .await?;
        if !dry_run {
            self.ledger.apply(user, change).await?;
        }
        Ok(report)
    }

    /// Runs one rule, even while it is off, on values that are not saved.
    pub async fn test(
        &self,
        user: UserId,
        id: Uuid,
        values: TransactionInput,
        import: Option<Uuid>,
    ) -> DomainResult<RuleTest> {
        let rules = self.scoped_rules(user, RuleScope::Rule(id)).await?;
        let actions = self.rule(user, id).await?.values.actions;
        self.try_rules(user, &rules, actions, values, import).await
    }

    /// Runs a rule that is not saved on values that are not saved.
    pub async fn test_draft(
        &self,
        user: UserId,
        when: Condition,
        actions: Vec<Action>,
        values: TransactionInput,
    ) -> DomainResult<RuleTest> {
        let now = self.clock.now();
        let group = RuleGroupInput {
            title: "Test".to_owned(),
            description: None,
            sort_order: 0,
            active: true,
        };
        let group = RuleGroup::new(user, group, now)?;
        let rule = RuleInput {
            title: "Test".to_owned(),
            description: None,
            sort_order: 0,
            active: true,
            stop_processing: false,
            run_on_create: false,
            when,
            actions: actions.clone(),
        };
        let rule = Rule::new(user, group.id, rule, now)?;
        let rules = RuleSet::new(vec![group], vec![rule]);
        self.try_rules(user, &rules, actions, values, None).await
    }

    async fn try_rules(
        &self,
        user: UserId,
        rules: &RuleSet,
        actions: Vec<Action>,
        values: TransactionInput,
        import: Option<Uuid>,
    ) -> DomainResult<RuleTest> {
        let context = self.context(user).await?;
        check_pair(
            &context.accounts,
            values.source_account_id,
            values.destination_account_id,
        )?;
        let transaction = Transaction::new(user, values, import, self.clock.now())?;
        let walked = rules.walk(transaction, &context);
        Ok(RuleTest {
            matched: walked.matched,
            actions: if walked.matched { actions } else { Vec::new() },
            warnings: walked.warnings,
        })
    }

    async fn scoped_rules(&self, user: UserId, scope: RuleScope) -> DomainResult<RuleSet> {
        let (group, rules) = match scope {
            RuleScope::Rule(id) => {
                let mut rule = self.rule(user, id).await?;
                rule.values.active = true;
                (rule.group_id, vec![rule])
            }
            RuleScope::Group(id) => (id, self.rules(user, id).await?),
        };
        let mut group = self.group(user, group).await?;
        group.values.active = true;
        Ok(RuleSet::new(vec![group], rules))
    }

    async fn context(&self, user: UserId) -> DomainResult<RuleContext> {
        Ok(RuleContext {
            accounts: self.accounts.directory(user).await?,
            taxonomy: self.taxonomy.directory(user).await?,
        })
    }
}

/// The rules that run on every new transaction of `user`.
pub(crate) async fn on_create_rules(
    repository: &dyn RuleRepository,
    user: UserId,
) -> DomainResult<RuleSet> {
    let mut rules = repository.rules(user).await?;
    rules.retain(|rule| rule.values.run_on_create);
    if rules.is_empty() {
        return Ok(RuleSet::default());
    }
    Ok(RuleSet::new(repository.groups(user).await?, rules))
}

fn push_new<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
    }
}

fn missing_group(id: Uuid) -> DomainError {
    DomainError::not_found("RuleGroup", id.to_string())
}

fn missing_rule(id: Uuid) -> DomainError {
    DomainError::not_found("Rule", id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timed_out_rule_evaluation_returns_no_changes() {
        let evaluation = RuleEvaluation {
            rules: RuleSet::default(),
            context: RuleContext::default(),
            transactions: Vec::new(),
            now: Timestamp::UNIX_EPOCH,
            dry_run: false,
        };
        let error = evaluation.run(|| true).expect_err("deadline");
        assert_eq!(error.code(), "RULES_TIMEOUT");
    }
}
