use std::fmt;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::text;
use crate::shared::types::UserId;

const MAX_ACCOUNT_NUMBER: usize = 2100;
const MAX_NAME: usize = 200;
/// Stands for every card or account of a bank without a variant of its own.
pub const DEFAULT_VARIANT: &str = "default";

/// Which mails carry statements of an account.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MailRules {
    pub subjects: Vec<String>,
    pub body_contains: Vec<String>,
    pub from_addresses: Vec<String>,
}

/// Which statement text belongs to an account.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextRules {
    pub text_contains: Vec<String>,
    pub text_not_contains: Vec<String>,
}

/// Sealed at rest as one value. `Debug` hides it.
#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountSecrets {
    pub account_number: String,
    /// Passwords of the account's statement files.
    pub passwords: Vec<String>,
    pub mail: Option<MailRules>,
    pub statement: Option<TextRules>,
}

impl fmt::Debug for AccountSecrets {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AccountSecrets([redacted])")
    }
}

/// What the owner enters for an account.
#[derive(Clone, Debug)]
pub struct AccountDraft {
    pub account_type: AccountType,
    pub bank: String,
    pub variant: Option<String>,
    pub opening_date: Date,
    pub closing_date: Option<Date>,
    pub secrets: AccountSecrets,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub account_type: AccountType,
    pub bank: String,
    pub variant: Option<String>,
    pub label: String,
    pub opening_date: Date,
    pub closing_date: Option<Date>,
    pub secrets: AccountSecrets,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Account {
    pub fn new(user_id: UserId, draft: AccountDraft, now: Timestamp) -> DomainResult<Self> {
        if draft.account_type.is_system() {
            return Err(Self::system_refusal());
        }
        let draft = draft.checked()?;
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            label: draft.label(),
            account_type: draft.account_type,
            bank: draft.bank,
            variant: draft.variant,
            opening_date: draft.opening_date,
            closing_date: draft.closing_date,
            secrets: draft.secrets,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn system(user_id: UserId, account_type: AccountType, now: Timestamp, today: Date) -> Self {
        let label = account_type.system_label().to_owned();
        Self {
            id: Uuid::now_v7(),
            user_id,
            account_type,
            bank: label.clone(),
            variant: None,
            label,
            opening_date: today,
            closing_date: None,
            secrets: AccountSecrets::default(),
            created_at: now,
            updated_at: now,
        }
    }

    /// The account with `draft`'s values. The label only follows a change of product.
    pub fn updated(&self, draft: AccountDraft, now: Timestamp) -> DomainResult<Self> {
        if self.account_type.is_system() || draft.account_type.is_system() {
            return Err(Self::system_refusal());
        }
        let draft = draft.checked()?;
        let renamed = (draft.account_type, &draft.bank, &draft.variant) != self.product();
        Ok(Self {
            id: self.id,
            user_id: self.user_id,
            label: if renamed {
                draft.label()
            } else {
                self.label.clone()
            },
            account_type: draft.account_type,
            bank: draft.bank,
            variant: draft.variant,
            opening_date: draft.opening_date,
            closing_date: draft.closing_date,
            secrets: draft.secrets,
            created_at: self.created_at,
            updated_at: now,
        })
    }

    /// What the owner has at the bank, which the label names.
    pub fn product(&self) -> (AccountType, &String, &Option<String>) {
        (self.account_type, &self.bank, &self.variant)
    }

    pub fn draft(&self) -> AccountDraft {
        AccountDraft {
            account_type: self.account_type,
            bank: self.bank.clone(),
            variant: self.variant.clone(),
            opening_date: self.opening_date,
            closing_date: self.closing_date,
            secrets: self.secrets.clone(),
        }
    }

    /// An account stays open through its closing date.
    pub fn is_closed(&self, today: Date) -> bool {
        self.closing_date.is_some_and(|closing| closing < today)
    }

    pub fn check_not_system(&self) -> DomainResult<()> {
        if self.account_type.is_system() {
            return Err(Self::system_refusal());
        }
        Ok(())
    }

    pub fn check_has_statements(&self) -> DomainResult<()> {
        self.check_not_system()?;
        if !self.account_type.has_statements() {
            return Err(DomainError::validation(
                "Statements are not supported for this account type.",
            ));
        }
        Ok(())
    }

    fn system_refusal() -> DomainError {
        DomainError::validation("This operation is not allowed on system accounts.")
    }
}

impl AccountDraft {
    fn checked(mut self) -> DomainResult<Self> {
        self.bank = text::required(&self.bank, "bank", MAX_NAME, "Bank is invalid.")?;
        self.variant = text::optional(
            self.variant.as_deref(),
            "variant",
            MAX_NAME,
            "Variant is invalid.",
        )?
        .filter(|variant| variant != DEFAULT_VARIANT);
        self.secrets.account_number = text::required(
            &self.secrets.account_number,
            "accountNumber",
            MAX_ACCOUNT_NUMBER,
            "Account number is invalid.",
        )?;
        if self
            .closing_date
            .is_some_and(|closing| closing < self.opening_date)
        {
            return Err(DomainError::validation(
                "Closing date must not be before the opening date.",
            )
            .with_field("closingDate"));
        }
        Ok(self)
    }

    fn label(&self) -> String {
        match &self.variant {
            Some(variant) => format!("{} ({variant})", self.bank),
            None => self.bank.clone(),
        }
    }
}
