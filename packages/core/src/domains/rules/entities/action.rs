use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::domains::ledger::entities::MAX_TAGS;
use crate::domains::rules::entities::values::RuleText;
use crate::shared::errors::{DomainError, DomainResult};

const MAX_ACTIONS: usize = 20;

/// What a rule does to a transaction it matches.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    SetCategory {
        category_id: Uuid,
        subcategory_id: Option<Uuid>,
    },
    ClearCategory,
    AddTag {
        tag_id: Uuid,
    },
    RemoveTag {
        tag_id: Uuid,
    },
    ClearTags,
    SetTags {
        tag_ids: Vec<Uuid>,
    },
    SetDescription {
        value: RuleText,
    },
    AppendDescription {
        value: RuleText,
    },
    PrependDescription {
        value: RuleText,
    },
    /// Replaces the first `find`, in any case.
    ReplaceInDescription {
        find: RuleText,
        #[serde(default)]
        replace: String,
    },
    SetRefNo {
        value: RuleText,
    },
    ClearRefNo,
    SetSourceAccount {
        account_id: Uuid,
    },
    SetDestinationAccount {
        account_id: Uuid,
    },
    SetSourceSystem {
        account_type: AccountType,
    },
    SetDestinationSystem {
        account_type: AccountType,
    },
    DeleteTransaction,
}

pub fn parse_actions(value: &Value) -> DomainResult<Vec<Action>> {
    let actions = Vec::<Action>::deserialize(value)
        .map_err(|error| refused("Action is invalid.").with_context("reason", error.to_string()))?;
    if actions.len() > MAX_ACTIONS {
        return Err(refused("Too many actions.").with_context("max", MAX_ACTIONS));
    }
    for action in &actions {
        match action {
            Action::SetTags { tag_ids } if tag_ids.len() > MAX_TAGS => {
                return Err(refused("Too many tags.").with_context("max", MAX_TAGS));
            }
            Action::SetSourceSystem { account_type }
                if !(account_type.is_system() && account_type.gives_income()) =>
            {
                return Err(refused("System account type is invalid."));
            }
            Action::SetDestinationSystem { account_type }
                if !(account_type.is_system() && account_type.takes_spending()) =>
            {
                return Err(refused("System account type is invalid."));
            }
            _ => {}
        }
    }
    Ok(actions)
}

fn refused(message: &str) -> DomainError {
    DomainError::validation(message).with_field("actions")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_actions_of_the_node_app() {
        let id = Uuid::now_v7();
        let actions = parse_actions(&json!([
            {"type": "set_category", "categoryId": id},
            {"type": "replace_in_description", "find": " UPI ", "replace": ""},
            {"type": "set_source_system", "accountType": "revenue"},
            {"type": "delete_transaction"},
        ]))
        .expect("valid");
        assert_eq!(
            actions[0],
            Action::SetCategory {
                category_id: id,
                subcategory_id: None
            }
        );
        assert_eq!(actions.len(), 4);
    }

    #[test]
    fn refuses_bad_actions() {
        for (actions, message) in [
            (json!({}), "Action is invalid."),
            (json!([{"type": "nope"}]), "Action is invalid."),
            (
                json!([{"type": "set_ref_no", "value": ""}]),
                "Action is invalid.",
            ),
            (
                json!([{"type": "set_source_system", "accountType": "expense"}]),
                "System account type is invalid.",
            ),
            (
                json!([{"type": "set_destination_system", "accountType": "bank"}]),
                "System account type is invalid.",
            ),
            (
                json!(vec![json!({"type": "clear_tags"}); 21]),
                "Too many actions.",
            ),
        ] {
            let error = parse_actions(&actions).expect_err("must be refused");
            assert_eq!(error.to_string(), message, "{actions}");
        }
    }
}
