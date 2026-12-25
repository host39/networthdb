use std::collections::HashMap;
use std::sync::Arc;

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::{Account, AccountDraft, AccountType};
use crate::domains::accounts::repositories::AccountRepository;
use crate::domains::cards::services::CardService;
use crate::domains::ledger::repositories::LedgerRepository;
use crate::ports::clock::Clock;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::UserId;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AccountStatus {
    #[default]
    Open,
    Closed,
    All,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AccountSort {
    #[default]
    Label,
    AccountType,
    CurrentBalance,
}

#[derive(Clone, Debug, Default)]
pub struct AccountListQuery {
    pub account_type: Option<AccountType>,
    pub status: AccountStatus,
    /// Matches the label or the bank, in any case.
    pub search: Option<String>,
    pub sort: AccountSort,
    pub descending: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountWithBalance {
    pub account: Account,
    pub current_balance: i64,
}

#[derive(Clone)]
pub struct AccountService {
    accounts: Arc<dyn AccountRepository>,
    ledger: Arc<dyn LedgerRepository>,
    cards: Arc<CardService>,
    clock: Arc<dyn Clock>,
}

impl AccountService {
    pub fn new(
        accounts: Arc<dyn AccountRepository>,
        ledger: Arc<dyn LedgerRepository>,
        cards: Arc<CardService>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            accounts,
            ledger,
            cards,
            clock,
        }
    }

    /// The owner's instrument accounts with their balance today.
    pub async fn list(
        &self,
        user: UserId,
        query: &AccountListQuery,
        today: Date,
    ) -> DomainResult<Vec<AccountWithBalance>> {
        let accounts = self.accounts.list(user).await?;
        let balances = self.ledger.balances(user, today).await?;
        let search = query
            .search
            .as_deref()
            .map(|text| text.trim().to_lowercase());

        let mut items: Vec<AccountWithBalance> = accounts
            .into_iter()
            .filter(|account| account.account_type.is_instrument())
            .filter(|account| {
                query
                    .account_type
                    .is_none_or(|kind| account.account_type == kind)
            })
            .filter(|account| match query.status {
                AccountStatus::Open => !account.is_closed(today),
                AccountStatus::Closed => account.is_closed(today),
                AccountStatus::All => true,
            })
            .filter(|account| {
                search.as_ref().is_none_or(|text| {
                    account.label.to_lowercase().contains(text)
                        || account.bank.to_lowercase().contains(text)
                })
            })
            .map(|account| AccountWithBalance {
                current_balance: balances.get(&account.id).copied().unwrap_or(0),
                account,
            })
            .collect();

        items.sort_by(|left, right| {
            let order = match query.sort {
                AccountSort::Label => left
                    .account
                    .label
                    .to_lowercase()
                    .cmp(&right.account.label.to_lowercase()),
                AccountSort::AccountType => left
                    .account
                    .account_type
                    .as_str()
                    .cmp(right.account.account_type.as_str()),
                AccountSort::CurrentBalance => left.current_balance.cmp(&right.current_balance),
            };
            let order = if query.descending {
                order.reverse()
            } else {
                order
            };
            order
                .then_with(|| left.account.label.cmp(&right.account.label))
                .then_with(|| left.account.id.cmp(&right.account.id))
        });
        Ok(items)
    }

    pub async fn get(&self, user: UserId, id: Uuid) -> DomainResult<Account> {
        self.accounts
            .get(user, id)
            .await?
            .ok_or_else(|| DomainError::not_found("Account", id.to_string()))
    }

    pub async fn create(&self, user: UserId, draft: AccountDraft) -> DomainResult<Account> {
        let mut account = Account::new(user, draft, self.clock.now())?;
        self.name_card(&mut account);
        self.accounts.insert(&account).await?;
        Ok(account)
    }

    /// Changes the account with `change`, which edits its current values.
    pub async fn update(
        &self,
        user: UserId,
        id: Uuid,
        change: impl FnOnce(&mut AccountDraft) + Send,
    ) -> DomainResult<Account> {
        let account = self.get(user, id).await?;
        let mut draft = account.draft();
        change(&mut draft);
        let mut updated = account.updated(draft, self.clock.now())?;
        if updated.product() != account.product() {
            self.name_card(&mut updated);
        }
        self.accounts.update(&updated).await?;
        Ok(updated)
    }

    /// Labels a credit card with the name in its catalog.
    fn name_card(&self, account: &mut Account) {
        if account.account_type == AccountType::CreditCard
            && let Some(title) = self.cards.title(&account.bank, account.variant.as_deref())
        {
            account.label = title.to_owned();
        }
    }

    pub async fn delete(&self, user: UserId, id: Uuid) -> DomainResult<()> {
        self.get(user, id).await?.check_not_system()?;
        self.accounts.delete(user, id).await
    }

    /// Every account of `user` by id, with the system accounts created when they are missing.
    pub async fn directory(&self, user: UserId) -> DomainResult<AccountDirectory> {
        let directory = AccountDirectory::new(self.accounts.list(user).await?);
        let missing: Vec<Account> = AccountType::SYSTEM
            .into_iter()
            .filter(|kind| directory.system(*kind).is_none())
            .map(|kind| Account::system(user, kind, self.clock.now(), self.clock.today()))
            .collect();
        if missing.is_empty() {
            return Ok(directory);
        }
        self.accounts.insert_missing_system(&missing).await?;
        Ok(AccountDirectory::new(self.accounts.list(user).await?))
    }
}

/// The accounts of one owner.
#[derive(Clone, Debug, Default)]
pub struct AccountDirectory {
    accounts: HashMap<Uuid, Account>,
}

impl AccountDirectory {
    pub fn new(accounts: Vec<Account>) -> Self {
        Self {
            accounts: accounts
                .into_iter()
                .map(|account| (account.id, account))
                .collect(),
        }
    }

    pub fn get(&self, id: Uuid) -> Option<&Account> {
        self.accounts.get(&id)
    }

    pub fn require(&self, id: Uuid) -> DomainResult<&Account> {
        self.get(id)
            .ok_or_else(|| DomainError::not_found("Account", id.to_string()))
    }

    pub fn system(&self, kind: AccountType) -> Option<&Account> {
        self.accounts
            .values()
            .find(|account| account.account_type == kind && kind.is_system())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Account> {
        self.accounts.values()
    }
}
