//! Read queries over one account owner's ledger snapshot, without storage dependencies.

use std::cmp::Reverse;
use std::collections::HashMap;

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::domains::ledger::entities::{Transaction, TransactionInput};
use crate::domains::ledger::repositories::{AccountTotals, TransactionFilter};
use crate::domains::ledger::services::RangeSummary;
use crate::shared::dates::day_before;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::{PaginatedResult, PaginationOptions};

struct Row {
    transaction: Transaction,
    description_lower: String,
}

/// Read-only, sorted, and normalized once when the caller loads its snapshot.
pub struct LedgerSnapshot {
    rows: Vec<Row>,
    accounts: HashMap<Uuid, AccountType>,
}

impl LedgerSnapshot {
    pub fn new(mut transactions: Vec<Transaction>, accounts: HashMap<Uuid, AccountType>) -> Self {
        transactions.sort_unstable_by_key(|row| Reverse((row.values.date, row.created_at, row.id)));
        let rows = transactions
            .into_iter()
            .map(|transaction| Row {
                description_lower: transaction.values.description.to_lowercase(),
                transaction,
            })
            .collect();
        Self { rows, accounts }
    }

    pub fn list(
        &self,
        filter: &TransactionFilter,
        page: PaginationOptions,
    ) -> PaginatedResult<&Transaction> {
        let mut result = PaginatedResult {
            items: Vec::new(),
            total: 0,
        };
        for row in self.matching(filter) {
            if result.total >= u64::from(page.offset) && result.items.len() < page.limit as usize {
                result.items.push(row);
            }
            result.total += 1;
        }
        result
    }

    pub fn balance(&self, account: Uuid, on: Date) -> DomainResult<i64> {
        self.require_account(account)?;
        amount(
            self.rows
                .iter()
                .map(|row| &row.transaction.values)
                .filter(|row| row.date <= on)
                .map(|row| movement(row, account))
                .sum(),
        )
    }

    pub fn summary(
        &self,
        account: Uuid,
        mut filter: TransactionFilter,
        today: Date,
    ) -> DomainResult<RangeSummary> {
        self.require_account(account)?;
        filter.account_id = Some(account);
        let range = filter.range.unwrap_or_else(|| {
            let first = self
                .rows
                .iter()
                .rev()
                .map(|row| &row.transaction.values)
                .find(|row| row.involves(account))
                .map(|row| row.date);
            RangeSummary::bounds(first, today)
        });
        let mut credit = 0;
        let mut debit = 0;
        let mut count = 0;
        for row in self.matching(&filter) {
            let change = movement(&row.values, account);
            credit += change.max(0);
            debit += (-change).max(0);
            count += 1;
        }
        let totals = AccountTotals {
            credit: amount(credit)?,
            debit: amount(debit)?,
            count,
        };
        Ok(RangeSummary::from_totals(
            range,
            self.balance(account, day_before(range.from))?,
            self.balance(account, range.to)?,
            totals,
        ))
    }

    fn matching<'a>(&'a self, filter: &TransactionFilter) -> impl Iterator<Item = &'a Transaction> {
        let word = filter.word.as_deref().map(str::to_lowercase);
        self.rows
            .iter()
            .filter(move |row| {
                matches_fields(&row.transaction.values, filter)
                    && word
                        .as_deref()
                        .is_none_or(|word| row.description_lower.contains(word))
                    && (!filter.uncategorized_spend
                        || self.is_uncategorized_spending(&row.transaction.values))
            })
            .map(|row| &row.transaction)
    }

    fn is_uncategorized_spending(&self, row: &TransactionInput) -> bool {
        row.category_id.is_none()
            && self
                .accounts
                .get(&row.source_account_id)
                .is_some_and(|kind| kind.is_instrument())
            && self
                .accounts
                .get(&row.destination_account_id)
                .is_some_and(|kind| kind.takes_spending())
    }

    fn require_account(&self, id: Uuid) -> DomainResult<()> {
        if self.accounts.contains_key(&id) {
            return Ok(());
        }
        Err(DomainError::not_found("Account", id.to_string()))
    }
}

fn matches_fields(row: &TransactionInput, filter: &TransactionFilter) -> bool {
    filter.account_id.is_none_or(|id| row.involves(id))
        && filter
            .counterpart_account_id
            .is_none_or(|id| row.involves(id))
        && filter.range.is_none_or(|range| range.contains(row.date))
        && filter
            .category_id
            .is_none_or(|id| row.category_id == Some(id))
        && filter
            .subcategory_id
            .is_none_or(|id| row.subcategory_id == Some(id))
        && filter.tag_id.is_none_or(|id| row.tag_ids.contains(&id))
        && filter
            .source_account_id
            .is_none_or(|id| row.source_account_id == id)
        && filter
            .destination_account_id
            .is_none_or(|id| row.destination_account_id == id)
        && filter.amount_min.is_none_or(|min| row.amount >= min)
        && filter.amount_max.is_none_or(|max| row.amount <= max)
}

fn movement(row: &TransactionInput, account: Uuid) -> i128 {
    let amount = i128::from(row.amount);
    if row.destination_account_id == account {
        amount
    } else if row.source_account_id == account {
        -amount
    } else {
        0
    }
}

fn amount(value: i128) -> DomainResult<i64> {
    i64::try_from(value).map_err(|_| DomainError::validation("The ledger total is too large."))
}
