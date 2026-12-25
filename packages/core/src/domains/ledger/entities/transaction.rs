use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::MAX_AMOUNT;
use crate::shared::text;
use crate::shared::types::UserId;

pub const MAX_TAGS: usize = 20;
const MAX_DESCRIPTION: usize = 16_384;
const MAX_REFERENCE: usize = 4096;

/// The values of a transaction that its owner and the rules can change.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionInput {
    pub date: Date,
    /// Minor units, always positive: the money goes from the source to the destination.
    pub amount: i64,
    pub source_account_id: Uuid,
    pub destination_account_id: Uuid,
    pub description: String,
    pub ref_no: Option<String>,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    /// Sorted, each once.
    pub tag_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    #[serde(flatten)]
    pub values: TransactionInput,
    pub import_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A batch of transactions that is replaced or deleted as one.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionImport {
    pub id: Uuid,
    #[serde(skip, default = "UserId::missing")]
    pub user_id: UserId,
    pub account_id: Uuid,
    pub created_at: Timestamp,
}

impl TransactionImport {
    pub fn new(user_id: UserId, account_id: Uuid, now: Timestamp) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            account_id,
            created_at: now,
        }
    }
}

impl TransactionInput {
    pub fn checked(mut self) -> DomainResult<Self> {
        if self.source_account_id == self.destination_account_id {
            return Err(DomainError::validation(
                "Source and destination accounts must differ.",
            ));
        }
        if self.amount <= 0 {
            return Err(DomainError::validation("Amount must be positive.").with_field("amount"));
        }
        if self.amount > MAX_AMOUNT {
            return Err(DomainError::validation("Amount is too large.").with_field("amount"));
        }
        self.description = text::required(
            &self.description,
            "description",
            MAX_DESCRIPTION,
            "Description is empty or too long.",
        )?;
        self.ref_no = text::optional(
            self.ref_no.as_deref(),
            "refNo",
            MAX_REFERENCE,
            "Reference is too long.",
        )?;
        if self.subcategory_id.is_some() && self.category_id.is_none() {
            return Err(DomainError::validation(
                "Subcategory requires a parent category.",
            ));
        }
        self.tag_ids.sort_unstable();
        self.tag_ids.dedup();
        if self.tag_ids.len() > MAX_TAGS {
            return Err(DomainError::validation("Too many tags.")
                .with_field("tagIds")
                .with_context("max", MAX_TAGS));
        }
        Ok(self)
    }

    pub fn involves(&self, account: Uuid) -> bool {
        self.source_account_id == account || self.destination_account_id == account
    }
}

impl Transaction {
    pub fn new(
        user_id: UserId,
        values: TransactionInput,
        import_id: Option<Uuid>,
        now: Timestamp,
    ) -> DomainResult<Self> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            values: values.checked()?,
            import_id,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn updated(&self, values: TransactionInput, now: Timestamp) -> DomainResult<Self> {
        Ok(Self {
            values: values.checked()?,
            updated_at: Self::next_update(self.updated_at, now),
            ..self.clone()
        })
    }

    /// Keep a distinct version at the precision both stores support.
    pub fn next_update(previous: Timestamp, now: Timestamp) -> Timestamp {
        let next = Timestamp::from_microsecond(previous.as_microsecond().saturating_add(1));
        now.max(next.unwrap_or(previous))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn input() -> TransactionInput {
        TransactionInput {
            date: date(2024, 6, 15),
            amount: 100,
            source_account_id: Uuid::now_v7(),
            destination_account_id: Uuid::now_v7(),
            description: "  Coffee  ".to_owned(),
            ref_no: Some("  ".to_owned()),
            category_id: None,
            subcategory_id: None,
            tag_ids: Vec::new(),
        }
    }

    #[test]
    fn trims_text_and_drops_repeated_tags() {
        let tag = Uuid::now_v7();
        let checked = TransactionInput {
            tag_ids: vec![tag, tag],
            ..input()
        }
        .checked()
        .expect("valid");
        assert_eq!(checked.description, "Coffee");
        assert_eq!(checked.ref_no, None);
        assert_eq!(checked.tag_ids, [tag]);
    }

    #[test]
    fn refuses_invalid_values() {
        let same = Uuid::now_v7();
        for (change, message) in [
            (
                TransactionInput {
                    source_account_id: same,
                    destination_account_id: same,
                    ..input()
                },
                "Source and destination accounts must differ.",
            ),
            (
                TransactionInput {
                    amount: 0,
                    ..input()
                },
                "Amount must be positive.",
            ),
            (
                TransactionInput {
                    amount: MAX_AMOUNT + 1,
                    ..input()
                },
                "Amount is too large.",
            ),
            (
                TransactionInput {
                    description: " ".to_owned(),
                    ..input()
                },
                "Description is empty or too long.",
            ),
            (
                TransactionInput {
                    subcategory_id: Some(same),
                    ..input()
                },
                "Subcategory requires a parent category.",
            ),
            (
                TransactionInput {
                    tag_ids: (0..21).map(|_| Uuid::now_v7()).collect(),
                    ..input()
                },
                "Too many tags.",
            ),
        ] {
            assert_eq!(change.checked().expect_err(message).to_string(), message);
        }
    }
}
