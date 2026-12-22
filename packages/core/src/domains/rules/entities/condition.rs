use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::domains::rules::entities::values::{Pattern, RuleText};
use crate::shared::errors::{DomainError, DomainResult};

const MAX_TRIGGERS: usize = 20;
const MAX_DEPTH: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operator {
    And,
    Or,
}

/// When a rule applies: a trigger, or a group of conditions.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "Value", into = "Value")]
pub enum Condition {
    Group(Operator, Vec<Condition>),
    Trigger(Box<Trigger>),
}

/// Text is compared without case. Amounts are minor units.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Trigger {
    DescriptionContains {
        value: RuleText,
    },
    DescriptionNotContains {
        value: RuleText,
    },
    DescriptionIs {
        value: RuleText,
    },
    DescriptionIsNot {
        value: RuleText,
    },
    DescriptionStarts {
        value: RuleText,
    },
    DescriptionEnds {
        value: RuleText,
    },
    DescriptionMatchesRegex {
        value: Pattern,
    },
    RefContains {
        value: RuleText,
    },
    RefNotContains {
        value: RuleText,
    },
    RefIs {
        value: RuleText,
    },
    RefIsNot {
        value: RuleText,
    },
    RefStarts {
        value: RuleText,
    },
    RefEnds {
        value: RuleText,
    },
    RefMatchesRegex {
        value: Pattern,
    },
    RefIsEmpty,
    RefIsSet,
    AmountExactly {
        amount: i64,
    },
    AmountNot {
        amount: i64,
    },
    AmountLess {
        amount: i64,
    },
    AmountLessOrEqual {
        amount: i64,
    },
    AmountGreater {
        amount: i64,
    },
    AmountGreaterOrEqual {
        amount: i64,
    },
    AmountBetween {
        min: i64,
        max: i64,
    },
    DateIs {
        date: Date,
    },
    DateIsNot {
        date: Date,
    },
    DateBefore {
        date: Date,
    },
    DateAfter {
        date: Date,
    },
    DateOnOrBefore {
        date: Date,
    },
    DateOnOrAfter {
        date: Date,
    },
    DateBetween {
        from: Date,
        to: Date,
    },
    /// Monday is 1.
    DateWeekdayIs {
        weekday: i8,
    },
    DateMonthIs {
        month: i8,
    },
    SourceAccountIs {
        account_id: Uuid,
    },
    SourceAccountIsNot {
        account_id: Uuid,
    },
    DestinationAccountIs {
        account_id: Uuid,
    },
    DestinationAccountIsNot {
        account_id: Uuid,
    },
    EitherAccountIs {
        account_id: Uuid,
    },
    EitherAccountIsNot {
        account_id: Uuid,
    },
    SourceAccountTypeIs {
        account_type: AccountType,
    },
    DestinationAccountTypeIs {
        account_type: AccountType,
    },
    EitherAccountTypeIs {
        account_type: AccountType,
    },
    SourceIsSystem,
    DestinationIsSystem,
    SourceIsInstrument,
    DestinationIsInstrument,
    PairIsTransfer,
    PairIsSpend,
    PairIsIncome,
    CategoryIs {
        category_id: Uuid,
    },
    CategoryIsNot {
        category_id: Uuid,
    },
    HasCategory,
    HasNoCategory,
    SubcategoryIs {
        subcategory_id: Uuid,
    },
    SubcategoryIsNot {
        subcategory_id: Uuid,
    },
    TagIs {
        tag_id: Uuid,
    },
    TagIsNot {
        tag_id: Uuid,
    },
    HasNoTags,
    HasAnyTag,
    HasImport,
    HasNoImport,
    ImportIdIs {
        import_id: Uuid,
    },
}

impl From<Condition> for Value {
    fn from(condition: Condition) -> Self {
        condition.to_json()
    }
}

impl TryFrom<Value> for Condition {
    type Error = DomainError;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl Condition {
    /// Reads `{"op": "and" | "or", "items": [...]}` or `{"type": ..., ...}`.
    pub fn parse(value: &Value) -> DomainResult<Self> {
        let mut triggers = 0;
        let condition = Self::parse_node(value, 1, &mut triggers)?;
        if triggers > MAX_TRIGGERS {
            return Err(refused("Too many triggers.").with_context("max", MAX_TRIGGERS));
        }
        Ok(condition)
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Group(operator, items) => json!({
                "op": match operator {
                    Operator::And => "and",
                    Operator::Or => "or",
                },
                "items": items.iter().map(Self::to_json).collect::<Vec<_>>(),
            }),
            Self::Trigger(trigger) => json!(trigger),
        }
    }

    fn parse_node(value: &Value, depth: usize, triggers: &mut usize) -> DomainResult<Self> {
        let object = value
            .as_object()
            .ok_or_else(|| refused("Condition is invalid."))?;
        let Some(operator) = object.get("op") else {
            *triggers += 1;
            return Trigger::parse(object).map(|trigger| Self::Trigger(Box::new(trigger)));
        };
        let operator = match operator.as_str() {
            Some("and") => Operator::And,
            Some("or") => Operator::Or,
            _ => return Err(refused("Condition is invalid.")),
        };
        if depth > MAX_DEPTH {
            return Err(refused("Groups can only nest 4 levels deep."));
        }
        let items = object.get("items").and_then(Value::as_array);
        let items = items.ok_or_else(|| refused("Condition is invalid."))?;
        if items.is_empty() {
            return Err(refused("A group needs at least one condition."));
        }
        let items = items
            .iter()
            .map(|item| Self::parse_node(item, depth + 1, triggers))
            .collect::<DomainResult<_>>()?;
        Ok(Self::Group(operator, items))
    }
}

impl Trigger {
    fn parse(object: &Map<String, Value>) -> DomainResult<Self> {
        let trigger = Self::deserialize(object).map_err(|error| {
            refused("Condition is invalid.").with_context("reason", error.to_string())
        })?;
        match trigger {
            Self::AmountExactly { amount }
            | Self::AmountNot { amount }
            | Self::AmountLess { amount }
            | Self::AmountLessOrEqual { amount }
            | Self::AmountGreater { amount }
            | Self::AmountGreaterOrEqual { amount }
                if amount <= 0 =>
            {
                Err(refused("Amount must be positive."))
            }
            Self::AmountBetween { min, max } if min <= 0 || min > max => {
                Err(refused("Amount range is invalid."))
            }
            Self::DateBetween { from, to } if from > to => Err(refused("Date range is invalid.")),
            Self::DateWeekdayIs { weekday } if !(1..=7).contains(&weekday) => {
                Err(refused("Weekday must be 1 to 7."))
            }
            Self::DateMonthIs { month } if !(1..=12).contains(&month) => {
                Err(refused("Month must be 1 to 12."))
            }
            trigger => Ok(trigger),
        }
    }
}

fn refused(message: &str) -> DomainError {
    DomainError::validation(message).with_field("when")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(value: Value) -> String {
        Condition::parse(&value)
            .expect_err("must be refused")
            .to_string()
    }

    #[test]
    fn round_trips_through_json() {
        let value = json!({"op": "and", "items": [
            {"type": "description_contains", "value": "coffee"},
            {"op": "or", "items": [
                {"type": "date_between", "from": "2024-06-01", "to": "2024-06-30"},
                {"type": "source_account_type_is", "accountType": "credit_card"},
                {"type": "has_no_category"},
                {"type": "ref_matches_regex", "value": "^R\\d+$"},
            ]},
        ]});
        assert_eq!(Condition::parse(&value).expect("valid").to_json(), value);
    }

    #[test]
    fn refuses_bad_groups() {
        assert_eq!(error(json!([])), "Condition is invalid.");
        assert_eq!(
            error(json!({"op": "not", "items": []})),
            "Condition is invalid."
        );
        assert_eq!(
            error(json!({"op": "and", "items": []})),
            "A group needs at least one condition."
        );
        let trigger = json!({"type": "has_import"});
        let many = vec![trigger.clone(); MAX_TRIGGERS + 1];
        assert_eq!(
            error(json!({"op": "or", "items": many})),
            "Too many triggers."
        );
        let mut nested = trigger;
        for _ in 0..MAX_DEPTH {
            nested = json!({"op": "and", "items": [nested]});
        }
        assert!(Condition::parse(&nested).is_ok());
        assert_eq!(
            error(json!({"op": "and", "items": [nested]})),
            "Groups can only nest 4 levels deep."
        );
    }

    #[test]
    fn refuses_bad_triggers() {
        for (trigger, message) in [
            (json!({"type": "nope"}), "Condition is invalid."),
            (
                json!({"type": "description_is", "value": "  "}),
                "Condition is invalid.",
            ),
            (
                json!({"type": "ref_matches_regex", "value": "("}),
                "Condition is invalid.",
            ),
            (
                json!({"type": "ref_matches_regex", "value": "(?=x)"}),
                "Condition is invalid.",
            ),
            (
                json!({"type": "category_is", "categoryId": "x"}),
                "Condition is invalid.",
            ),
            (
                json!({"type": "amount_less", "amount": 0}),
                "Amount must be positive.",
            ),
            (
                json!({"type": "amount_between", "min": 5, "max": 4}),
                "Amount range is invalid.",
            ),
            (
                json!({"type": "date_between", "from": "2024-02-01", "to": "2024-01-01"}),
                "Date range is invalid.",
            ),
            (
                json!({"type": "date_weekday_is", "weekday": 8}),
                "Weekday must be 1 to 7.",
            ),
            (
                json!({"type": "date_month_is", "month": 0}),
                "Month must be 1 to 12.",
            ),
        ] {
            assert_eq!(error(trigger.clone()), message, "{trigger}");
        }
    }
}
