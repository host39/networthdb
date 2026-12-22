//! Evaluates rules against transactions. Pure: it reads and writes nothing.

use jiff::civil::Date;
use regex::{NoExpand, RegexBuilder};
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::domains::accounts::services::AccountDirectory;
use crate::domains::ledger::entities::{MAX_TAGS, Movement, Transaction, TransactionInput};
use crate::domains::rules::entities::{Action, Condition, Operator, Rule, RuleGroup, Trigger};
use crate::domains::taxonomy::services::TaxonomyDirectory;

/// What the transactions of one owner refer to.
#[derive(Clone, Debug, Default)]
pub struct RuleContext {
    pub accounts: AccountDirectory,
    pub taxonomy: TaxonomyDirectory,
}

/// The rules that run, in their order.
#[derive(Clone, Debug, Default)]
pub struct RuleSet {
    rules: Vec<Rule>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Walked {
    pub transaction: Transaction,
    pub matched: bool,
    pub deleted: bool,
    pub warnings: Vec<&'static str>,
}

impl RuleSet {
    /// The active rules of the active groups.
    pub fn new(mut groups: Vec<RuleGroup>, mut rules: Vec<Rule>) -> Self {
        groups.retain(|group| group.values.active);
        groups.sort_by_key(|group| (group.values.sort_order, group.created_at, group.id));
        rules.retain(|rule| rule.values.active);
        rules.sort_by_key(|rule| (rule.values.sort_order, rule.created_at, rule.id));
        Self {
            rules: groups
                .iter()
                .flat_map(|group| rules.iter().filter(|rule| rule.group_id == group.id))
                .cloned()
                .collect(),
        }
    }

    /// Applies each rule that matches. A later rule sees what the earlier ones changed.
    pub fn walk(&self, transaction: Transaction, context: &RuleContext) -> Walked {
        let mut walked = Walked {
            transaction,
            matched: false,
            deleted: false,
            warnings: Vec::new(),
        };
        for rule in &self.rules {
            if !matches(&rule.values.when, &walked.transaction, context) {
                continue;
            }
            walked.matched = true;
            walked.apply(&rule.values.actions, context);
            if walked.deleted || rule.values.stop_processing {
                break;
            }
        }
        walked
    }
}

impl Walked {
    /// An action that cannot run leaves the transaction as it is and adds a warning.
    fn apply(&mut self, actions: &[Action], context: &RuleContext) {
        for action in actions {
            if matches!(action, Action::DeleteTransaction) {
                self.deleted = true;
                return;
            }
            match changed(&self.transaction.values, action, context) {
                Ok(values) => self.transaction.values = values,
                Err(warning) => self.warnings.push(warning),
            }
        }
    }
}

fn changed(
    values: &TransactionInput,
    action: &Action,
    context: &RuleContext,
) -> Result<TransactionInput, &'static str> {
    let mut next = values.clone();
    let system = |kind: AccountType| {
        let account = context.accounts.system(kind);
        account
            .map(|account| account.id)
            .ok_or("System account was not found.")
    };
    match action {
        Action::SetCategory {
            category_id,
            subcategory_id,
        } => {
            check_category(context, *category_id, *subcategory_id)?;
            next.category_id = Some(*category_id);
            next.subcategory_id = *subcategory_id;
        }
        Action::ClearCategory => {
            next.category_id = None;
            next.subcategory_id = None;
        }
        Action::AddTag { tag_id } => {
            if !next.tag_ids.contains(tag_id) {
                check_tag(context, *tag_id)?;
                if next.tag_ids.len() >= MAX_TAGS {
                    return Err("Too many tags.");
                }
                next.tag_ids.push(*tag_id);
            }
        }
        Action::RemoveTag { tag_id } => next.tag_ids.retain(|id| id != tag_id),
        Action::ClearTags => next.tag_ids.clear(),
        Action::SetTags { tag_ids } => {
            tag_ids.iter().try_for_each(|id| check_tag(context, *id))?;
            next.tag_ids.clone_from(tag_ids);
        }
        Action::SetDescription { value } => next.description = value.as_str().to_owned(),
        Action::AppendDescription { value } => {
            next.description = format!("{} {}", next.description, value.as_str());
        }
        Action::PrependDescription { value } => {
            next.description = format!("{} {}", value.as_str(), next.description);
        }
        Action::ReplaceInDescription { find, replace } => {
            let find = RegexBuilder::new(&regex::escape(find.as_str()))
                .case_insensitive(true)
                .build()
                .map_err(|_| "Replacement text is invalid.")?;
            next.description = find
                .replace(&next.description, NoExpand(replace.trim()))
                .into_owned();
        }
        Action::SetRefNo { value } => next.ref_no = Some(value.as_str().to_owned()),
        Action::ClearRefNo => next.ref_no = None,
        Action::SetSourceAccount { account_id } => next.source_account_id = *account_id,
        Action::SetDestinationAccount { account_id } => next.destination_account_id = *account_id,
        Action::SetSourceSystem { account_type } => {
            next.source_account_id = system(*account_type)?;
        }
        Action::SetDestinationSystem { account_type } => {
            next.destination_account_id = system(*account_type)?;
        }
        Action::DeleteTransaction => {}
    }
    check_accounts(context, &next)?;
    next.checked().map_err(|_| "Validation failed.")
}

fn check_accounts(context: &RuleContext, values: &TransactionInput) -> Result<(), &'static str> {
    let kind = |id| {
        let account = context.accounts.get(id);
        account
            .map(|account| account.account_type)
            .ok_or("Account was not found.")
    };
    let source = kind(values.source_account_id)?;
    let destination = kind(values.destination_account_id)?;
    if values.source_account_id == values.destination_account_id
        || Movement::between(source, destination).is_none()
    {
        return Err("Account pair is invalid.");
    }
    Ok(())
}

fn check_category(
    context: &RuleContext,
    category: Uuid,
    subcategory: Option<Uuid>,
) -> Result<(), &'static str> {
    let find = |id| {
        let category = context.taxonomy.category(id);
        category.ok_or("Category was not found.")
    };
    if find(category)?.parent_id.is_some() {
        return Err("Category is invalid.");
    }
    match subcategory {
        Some(id) if find(id)?.parent_id != Some(category) => Err("Category is invalid."),
        _ => Ok(()),
    }
}

fn check_tag(context: &RuleContext, id: Uuid) -> Result<(), &'static str> {
    let tag = context.taxonomy.tag(id);
    tag.map(|_| ()).ok_or("Tag was not found.")
}

fn matches(condition: &Condition, transaction: &Transaction, context: &RuleContext) -> bool {
    match condition {
        Condition::Group(Operator::And, items) => {
            items.iter().all(|item| matches(item, transaction, context))
        }
        Condition::Group(Operator::Or, items) => {
            items.iter().any(|item| matches(item, transaction, context))
        }
        Condition::Trigger(trigger) => fires(trigger, transaction, context),
    }
}

fn fires(trigger: &Trigger, transaction: &Transaction, context: &RuleContext) -> bool {
    let values = &transaction.values;
    let (source, destination) = (values.source_account_id, values.destination_account_id);
    let kind = |id| context.accounts.get(id).map(|account| account.account_type);
    let movement = || Movement::between(kind(source)?, kind(destination)?);
    match trigger {
        Trigger::DescriptionContains { .. }
        | Trigger::DescriptionNotContains { .. }
        | Trigger::DescriptionIs { .. }
        | Trigger::DescriptionIsNot { .. }
        | Trigger::DescriptionStarts { .. }
        | Trigger::DescriptionEnds { .. }
        | Trigger::DescriptionMatchesRegex { .. } => {
            description_fires(trigger, &values.description)
        }
        Trigger::RefContains { .. }
        | Trigger::RefNotContains { .. }
        | Trigger::RefIs { .. }
        | Trigger::RefIsNot { .. }
        | Trigger::RefStarts { .. }
        | Trigger::RefEnds { .. }
        | Trigger::RefMatchesRegex { .. }
        | Trigger::RefIsEmpty
        | Trigger::RefIsSet => ref_fires(trigger, values.ref_no.as_deref()),
        Trigger::AmountExactly { amount } => values.amount == *amount,
        Trigger::AmountNot { amount } => values.amount != *amount,
        Trigger::AmountLess { amount } => values.amount < *amount,
        Trigger::AmountLessOrEqual { amount } => values.amount <= *amount,
        Trigger::AmountGreater { amount } => values.amount > *amount,
        Trigger::AmountGreaterOrEqual { amount } => values.amount >= *amount,
        Trigger::AmountBetween { min, max } => (*min..=*max).contains(&values.amount),
        Trigger::DateIs { .. }
        | Trigger::DateIsNot { .. }
        | Trigger::DateBefore { .. }
        | Trigger::DateAfter { .. }
        | Trigger::DateOnOrBefore { .. }
        | Trigger::DateOnOrAfter { .. }
        | Trigger::DateBetween { .. }
        | Trigger::DateWeekdayIs { .. }
        | Trigger::DateMonthIs { .. } => date_fires(trigger, values.date),
        Trigger::SourceAccountIs { account_id } => source == *account_id,
        Trigger::SourceAccountIsNot { account_id } => source != *account_id,
        Trigger::DestinationAccountIs { account_id } => destination == *account_id,
        Trigger::DestinationAccountIsNot { account_id } => destination != *account_id,
        Trigger::EitherAccountIs { account_id } => values.involves(*account_id),
        Trigger::EitherAccountIsNot { account_id } => !values.involves(*account_id),
        Trigger::SourceAccountTypeIs { account_type } => kind(source) == Some(*account_type),
        Trigger::DestinationAccountTypeIs { account_type } => {
            kind(destination) == Some(*account_type)
        }
        Trigger::EitherAccountTypeIs { account_type } => {
            kind(source) == Some(*account_type) || kind(destination) == Some(*account_type)
        }
        Trigger::SourceIsSystem => kind(source).is_some_and(AccountType::is_system),
        Trigger::DestinationIsSystem => kind(destination).is_some_and(AccountType::is_system),
        Trigger::SourceIsInstrument => kind(source).is_some_and(AccountType::is_instrument),
        Trigger::DestinationIsInstrument => {
            kind(destination).is_some_and(AccountType::is_instrument)
        }
        Trigger::PairIsTransfer => movement() == Some(Movement::Transfer),
        Trigger::PairIsSpend => movement() == Some(Movement::Spending),
        Trigger::PairIsIncome => movement() == Some(Movement::Income),
        Trigger::CategoryIs { category_id } => values.category_id == Some(*category_id),
        Trigger::CategoryIsNot { category_id } => values.category_id != Some(*category_id),
        Trigger::HasCategory => values.category_id.is_some(),
        Trigger::HasNoCategory => values.category_id.is_none(),
        Trigger::SubcategoryIs { subcategory_id } => values.subcategory_id == Some(*subcategory_id),
        Trigger::SubcategoryIsNot { subcategory_id } => {
            values.subcategory_id != Some(*subcategory_id)
        }
        Trigger::TagIs { tag_id } => values.tag_ids.contains(tag_id),
        Trigger::TagIsNot { tag_id } => !values.tag_ids.contains(tag_id),
        Trigger::HasNoTags => values.tag_ids.is_empty(),
        Trigger::HasAnyTag => !values.tag_ids.is_empty(),
        Trigger::HasImport => transaction.import_id.is_some(),
        Trigger::HasNoImport => transaction.import_id.is_none(),
        Trigger::ImportIdIs { import_id } => transaction.import_id == Some(*import_id),
    }
}

fn description_fires(trigger: &Trigger, description: &str) -> bool {
    let text = description.to_lowercase();
    match trigger {
        Trigger::DescriptionContains { value } => text.contains(&value.as_str().to_lowercase()),
        Trigger::DescriptionNotContains { value } => !text.contains(&value.as_str().to_lowercase()),
        Trigger::DescriptionIs { value } => text == value.as_str().to_lowercase(),
        Trigger::DescriptionIsNot { value } => text != value.as_str().to_lowercase(),
        Trigger::DescriptionStarts { value } => text.starts_with(&value.as_str().to_lowercase()),
        Trigger::DescriptionEnds { value } => text.ends_with(&value.as_str().to_lowercase()),
        Trigger::DescriptionMatchesRegex { value } => value.is_match(description),
        _ => false,
    }
}

/// Without a reference only the negative triggers fire.
fn ref_fires(trigger: &Trigger, ref_no: Option<&str>) -> bool {
    let Some(ref_no) = ref_no else {
        return matches!(
            trigger,
            Trigger::RefIsEmpty | Trigger::RefNotContains { .. } | Trigger::RefIsNot { .. }
        );
    };
    let text = ref_no.to_lowercase();
    match trigger {
        Trigger::RefContains { value } => text.contains(&value.as_str().to_lowercase()),
        Trigger::RefNotContains { value } => !text.contains(&value.as_str().to_lowercase()),
        Trigger::RefIs { value } => text == value.as_str().to_lowercase(),
        Trigger::RefIsNot { value } => text != value.as_str().to_lowercase(),
        Trigger::RefStarts { value } => text.starts_with(&value.as_str().to_lowercase()),
        Trigger::RefEnds { value } => text.ends_with(&value.as_str().to_lowercase()),
        Trigger::RefMatchesRegex { value } => value.is_match(ref_no),
        Trigger::RefIsSet => true,
        _ => false,
    }
}

fn date_fires(trigger: &Trigger, on: Date) -> bool {
    match trigger {
        Trigger::DateIs { date } => on == *date,
        Trigger::DateIsNot { date } => on != *date,
        Trigger::DateBefore { date } => on < *date,
        Trigger::DateAfter { date } => on > *date,
        Trigger::DateOnOrBefore { date } => on <= *date,
        Trigger::DateOnOrAfter { date } => on >= *date,
        Trigger::DateBetween { from, to } => (*from..=*to).contains(&on),
        Trigger::DateWeekdayIs { weekday } => on.weekday().to_monday_one_offset() == *weekday,
        Trigger::DateMonthIs { month } => on.month() == *month,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
