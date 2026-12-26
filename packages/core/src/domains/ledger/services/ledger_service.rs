use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::domains::accounts::services::{AccountDirectory, AccountService};
use crate::domains::ledger::entities::{
    Movement, Transaction, TransactionImport, TransactionInput,
};
use crate::domains::ledger::repositories::{
    AccountTotals, LedgerChange, LedgerRepository, TransactionFilter,
};
use crate::domains::ledger::services::csv::CsvRow;
use crate::domains::rules::engine::RuleContext;
use crate::domains::rules::repositories::RuleRepository;
use crate::domains::rules::services::on_create_rules;
use crate::domains::taxonomy::services::TaxonomyService;
use crate::ports::clock::Clock;
use crate::shared::dates::{DateRange, day_before};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::{PaginatedResult, PaginationOptions, UserId};

pub const MAX_BATCH: usize = 5000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RangeSummary {
    pub range: DateRange,
    /// The balance on the day before the range.
    pub opening: i64,
    pub closing: i64,
    pub credit: i64,
    pub debit: i64,
    pub count: u64,
}

impl RangeSummary {
    pub fn from_totals(
        range: DateRange,
        opening: i64,
        closing: i64,
        totals: AccountTotals,
    ) -> Self {
        Self {
            range,
            opening,
            closing,
            credit: totals.credit,
            debit: totals.debit,
            count: totals.count,
        }
    }

    pub fn bounds(first: Option<Date>, today: Date) -> DateRange {
        DateRange {
            from: first.unwrap_or(today).min(today),
            to: today,
        }
    }
}

#[derive(Clone)]
pub struct LedgerService {
    ledger: Arc<dyn LedgerRepository>,
    rules: Arc<dyn RuleRepository>,
    accounts: AccountService,
    taxonomy: TaxonomyService,
    clock: Arc<dyn Clock>,
}

impl LedgerService {
    pub fn new(
        ledger: Arc<dyn LedgerRepository>,
        rules: Arc<dyn RuleRepository>,
        accounts: AccountService,
        taxonomy: TaxonomyService,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            ledger,
            rules,
            accounts,
            taxonomy,
            clock,
        }
    }

    pub async fn list(
        &self,
        user: UserId,
        account: Uuid,
        filter: TransactionFilter,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Transaction>> {
        self.accounts.get(user, account).await?;
        let filter = TransactionFilter {
            account_id: Some(account),
            ..filter
        };
        self.ledger.list(user, &filter, Some(page)).await
    }

    /// Transactions of every account of the user.
    pub async fn list_all(
        &self,
        user: UserId,
        filter: TransactionFilter,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Transaction>> {
        self.ledger.list(user, &filter, Some(page)).await
    }

    pub async fn balance(&self, user: UserId, account: Uuid, on: Date) -> DomainResult<i64> {
        self.accounts.get(user, account).await?;
        let balances = self.ledger.balances(user, on).await?;
        Ok(balances.get(&account).copied().unwrap_or(0))
    }

    /// Balances around the range and the totals of the transactions that `filter` keeps. Without
    /// a range, everything from the first transaction until today, and later ones in the totals.
    pub async fn summary(
        &self,
        user: UserId,
        account: Uuid,
        filter: TransactionFilter,
        today: Date,
    ) -> DomainResult<RangeSummary> {
        self.accounts.get(user, account).await?;
        let range = match filter.range {
            Some(range) => range,
            None => {
                let first = self.ledger.first_date(user, Some(account)).await?;
                RangeSummary::bounds(first, today)
            }
        };
        let filter = TransactionFilter {
            account_id: Some(account),
            ..filter
        };
        let opening = self.ledger.balances(user, day_before(range.from)).await?;
        let closing = self.ledger.balances(user, range.to).await?;
        let totals = self.ledger.totals(user, account, &filter).await?;
        Ok(RangeSummary::from_totals(
            range,
            opening.get(&account).copied().unwrap_or(0),
            closing.get(&account).copied().unwrap_or(0),
            totals,
        ))
    }

    /// Adds one transaction of `account`. `None` when a rule deleted it.
    pub async fn create(
        &self,
        user: UserId,
        account: Uuid,
        input: TransactionInput,
    ) -> DomainResult<Option<Transaction>> {
        let context = self.context(user).await?;
        context.accounts.require(account)?;
        check(&context, &input)?;
        if !input.involves(account) {
            return Err(DomainError::not_found("Account", account.to_string()));
        }
        let transaction = Transaction::new(user, input, None, self.clock.now())?;
        let mut kept = self.with_rules(user, &context, vec![transaction]).await?;
        let change = LedgerChange {
            insert: kept.clone(),
            ..LedgerChange::default()
        };
        self.ledger.apply(user, change).await?;
        Ok(kept.pop())
    }

    /// Adds the transactions to an import. Returns those that the rules kept.
    pub async fn create_batch(
        &self,
        user: UserId,
        account: Uuid,
        import: Uuid,
        inputs: Vec<TransactionInput>,
    ) -> DomainResult<Vec<Transaction>> {
        self.import(user, account, import).await?;
        check_batch_size(inputs.len())?;
        let context = self.context(user).await?;
        let now = self.clock.now();
        let mut transactions = Vec::with_capacity(inputs.len());
        for input in inputs {
            if !input.involves(account) {
                return Err(DomainError::validation(
                    "Page account is invalid for this batch.",
                ));
            }
            check(&context, &input)?;
            transactions.push(Transaction::new(user, input, Some(import), now)?);
        }
        let kept = self.with_rules(user, &context, transactions).await?;
        let change = LedgerChange {
            insert: kept.clone(),
            ..LedgerChange::default()
        };
        self.ledger.apply(user, change).await?;
        Ok(kept)
    }

    pub async fn update(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
        input: TransactionInput,
    ) -> DomainResult<Transaction> {
        let mut updated = self.updated(user, account, vec![(id, input, None)]).await?;
        let change = LedgerChange {
            update: updated.clone(),
            ..LedgerChange::default()
        };
        self.ledger.apply(user, change).await?;
        updated
            .pop()
            .map(|(item, _)| item)
            .ok_or_else(|| missing(id))
    }

    /// Updates all of `items` or none.
    pub async fn update_many(
        &self,
        user: UserId,
        account: Uuid,
        items: Vec<(Uuid, TransactionInput, Option<Timestamp>)>,
    ) -> DomainResult<usize> {
        check_ids(
            items.iter().map(|(id, _, _)| *id),
            "Each transaction can only be updated once.",
        )?;
        let update = self.updated(user, account, items).await?;
        let count = update.len();
        let change = LedgerChange {
            update,
            ..LedgerChange::default()
        };
        self.ledger.apply(user, change).await?;
        Ok(count)
    }

    /// Deletes all of `ids` or none.
    pub async fn delete_many(
        &self,
        user: UserId,
        account: Uuid,
        items: Vec<(Uuid, Option<Timestamp>)>,
    ) -> DomainResult<usize> {
        let ids: Vec<_> = items.iter().map(|(id, _)| *id).collect();
        check_ids(
            ids.iter().copied(),
            "Each transaction can only be deleted once.",
        )?;
        self.accounts.get(user, account).await?;
        let existing = self.existing(user, account, &ids).await?;
        let delete = items
            .into_iter()
            .map(|(id, expected)| check_version(&existing[&id], expected).map(|seen| (id, seen)))
            .collect::<DomainResult<_>>()?;
        let count = ids.len();
        let change = LedgerChange {
            delete,
            ..LedgerChange::default()
        };
        self.ledger.apply(user, change).await?;
        Ok(count)
    }

    pub async fn create_import(
        &self,
        user: UserId,
        account: Uuid,
    ) -> DomainResult<TransactionImport> {
        self.accounts.get(user, account).await?;
        let import = TransactionImport::new(user, account, self.clock.now());
        self.ledger.insert_import(&import).await?;
        Ok(import)
    }

    /// Deletes the import with its transactions.
    pub async fn delete_import(&self, user: UserId, account: Uuid, id: Uuid) -> DomainResult<()> {
        self.import(user, account, id).await?;
        let change = LedgerChange {
            remove_import: Some(id),
            ..LedgerChange::default()
        };
        self.ledger.apply(user, change).await
    }

    /// Prepares the transactions of a statement for its import. The other side is the Unknown
    /// account, until a rule or the owner says better.
    pub async fn prepare_ingest(
        &self,
        user: UserId,
        account: Uuid,
        statement: Uuid,
        previous: Option<Uuid>,
        rows: Vec<CsvRow>,
    ) -> DomainResult<LedgerChange> {
        let context = self.context(user).await?;
        let unknown = context
            .accounts
            .system(AccountType::Unknown)
            .ok_or_else(|| DomainError::not_found("Account", "unknown"))?
            .id;
        let mut change = LedgerChange {
            remove_import: previous,
            synced_statement: Some(statement),
            ..LedgerChange::default()
        };
        if !rows.is_empty() {
            let import = TransactionImport::new(user, account, self.clock.now());
            let transactions = rows
                .into_iter()
                .map(|row| {
                    let input = row.into_input(account, unknown);
                    Transaction::new(user, input, Some(import.id), import.created_at)
                })
                .collect::<DomainResult<Vec<_>>>()?;
            change.insert = self.with_rules(user, &context, transactions).await?;
            change.add_import = Some(import);
        }
        Ok(change)
    }

    async fn context(&self, user: UserId) -> DomainResult<RuleContext> {
        Ok(RuleContext {
            accounts: self.accounts.directory(user).await?,
            taxonomy: self.taxonomy.directory(user).await?,
        })
    }

    async fn with_rules(
        &self,
        user: UserId,
        context: &RuleContext,
        transactions: Vec<Transaction>,
    ) -> DomainResult<Vec<Transaction>> {
        let rules = on_create_rules(self.rules.as_ref(), user).await?;
        Ok(transactions
            .into_iter()
            .map(|transaction| rules.walk(transaction, context))
            .filter(|walked| !walked.deleted)
            .map(|walked| walked.transaction)
            .collect())
    }

    async fn import(
        &self,
        user: UserId,
        account: Uuid,
        id: Uuid,
    ) -> DomainResult<TransactionImport> {
        self.accounts.get(user, account).await?;
        self.ledger
            .find_import(user, id)
            .await?
            .filter(|import| import.account_id == account)
            .ok_or_else(|| DomainError::not_found("TransactionImport", id.to_string()))
    }

    async fn updated(
        &self,
        user: UserId,
        account: Uuid,
        items: Vec<(Uuid, TransactionInput, Option<Timestamp>)>,
    ) -> DomainResult<Vec<(Transaction, Timestamp)>> {
        let context = self.context(user).await?;
        context.accounts.require(account)?;
        let ids: Vec<Uuid> = items.iter().map(|(id, _, _)| *id).collect();
        let existing = self.existing(user, account, &ids).await?;
        let now = self.clock.now();
        items
            .into_iter()
            .map(|(id, input, expected)| {
                let transaction = existing.get(&id).ok_or_else(|| missing(id))?;
                let seen = check_version(transaction, expected)?;
                check(&context, &input)?;
                Ok((transaction.updated(input, now)?, seen))
            })
            .collect()
    }

    /// The transactions with `ids`, all of which must belong to `account`.
    async fn existing(
        &self,
        user: UserId,
        account: Uuid,
        ids: &[Uuid],
    ) -> DomainResult<HashMap<Uuid, Transaction>> {
        let found: HashMap<Uuid, Transaction> = self
            .ledger
            .find(user, ids)
            .await?
            .into_iter()
            .filter(|transaction| transaction.values.involves(account))
            .map(|transaction| (transaction.id, transaction))
            .collect();
        match ids.iter().find(|id| !found.contains_key(id)) {
            Some(id) => Err(missing(*id)),
            None => Ok(found),
        }
    }
}

fn check_version(item: &Transaction, expected: Option<Timestamp>) -> DomainResult<Timestamp> {
    if expected.is_some_and(|expected| expected != item.updated_at) {
        return Err(DomainError::business_rule(
            "Something changed in the meantime. Load it again and retry.",
            "STALE",
        ));
    }
    Ok(item.updated_at)
}

fn check(context: &RuleContext, input: &TransactionInput) -> DomainResult<()> {
    check_pair(
        &context.accounts,
        input.source_account_id,
        input.destination_account_id,
    )?;
    context
        .taxonomy
        .check(input.category_id, input.subcategory_id, &input.tag_ids)
}

pub(crate) fn check_pair(
    accounts: &AccountDirectory,
    source: Uuid,
    destination: Uuid,
) -> DomainResult<Movement> {
    let source = accounts.require(source)?;
    let destination = accounts.require(destination)?;
    Movement::between(source.account_type, destination.account_type)
        .ok_or_else(|| DomainError::validation("Account pair is invalid."))
}

fn check_ids(ids: impl ExactSizeIterator<Item = Uuid>, repeated: &str) -> DomainResult<()> {
    if ids.len() == 0 {
        return Err(DomainError::validation("Choose at least one transaction."));
    }
    check_batch_size(ids.len())?;
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(DomainError::validation(repeated)
                .with_field("id")
                .with_context("id", id.to_string()));
        }
    }
    Ok(())
}

fn check_batch_size(count: usize) -> DomainResult<()> {
    if count > MAX_BATCH {
        return Err(DomainError::validation("Transaction batch is too large.")
            .with_context("max", MAX_BATCH)
            .with_context("count", count));
    }
    Ok(())
}

fn missing(id: Uuid) -> DomainError {
    DomainError::not_found("Transaction", id.to_string())
}
