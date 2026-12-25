use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// The last four stand for the other side of income and spending; every owner has one of each.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Bank,
    CreditCard,
    Loan,
    Stocks,
    Bonds,
    MutualFunds,
    Unknown,
    Revenue,
    Expense,
    Tumbler,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: Uuid,
    pub label: String,
    pub account_type: AccountType,
    pub bank: String,
    pub variant: Option<String>,
    pub opening_date: Date,
    pub closing_date: Option<Date>,
    pub account_number: String,
    pub has_passwords: bool,
    pub has_mail_settings: bool,
    pub has_statement_rules: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AccountListItem {
    #[serde(flatten)]
    pub account: Account,
    /// In minor units.
    pub current_balance: i64,
}

/// An account with what its edit form needs.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AccountDetails {
    #[serde(flatten)]
    pub account: Account,
    /// Passwords of the statement files, available in a person's session.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub passwords: Option<Vec<String>>,
    pub mail: Option<MailRules>,
    pub statement: Option<TextRules>,
}

/// Which mail carries the statements of an account.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct MailRules {
    pub subjects: Vec<String>,
    pub body_contains: Vec<String>,
    pub from_addresses: Vec<String>,
}

/// Which statement text belongs to an account.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TextRules {
    pub text_contains: Vec<String>,
    pub text_not_contains: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SystemAccount {
    pub id: Uuid,
    pub label: String,
    pub account_type: AccountType,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountRequest {
    pub account_type: AccountType,
    pub bank: String,
    pub variant: Option<String>,
    pub opening_date: Date,
    pub closing_date: Option<Date>,
    pub account_number: String,
    #[serde(default)]
    pub passwords: Vec<String>,
    pub mail: Option<MailRules>,
    pub statement: Option<TextRules>,
}

/// Fields left out keep their value.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields))]
#[serde(rename_all = "camelCase")]
pub struct UpdateAccountRequest {
    pub account_type: Option<AccountType>,
    pub bank: Option<String>,
    #[serde(default, deserialize_with = "crate::nullable")]
    pub variant: Option<Option<String>>,
    pub opening_date: Option<Date>,
    #[serde(default, deserialize_with = "crate::nullable")]
    pub closing_date: Option<Option<Date>>,
    pub account_number: Option<String>,
    pub passwords: Option<Vec<String>>,
    #[serde(default, deserialize_with = "crate::nullable")]
    pub mail: Option<Option<MailRules>>,
    #[serde(default, deserialize_with = "crate::nullable")]
    pub statement: Option<Option<TextRules>>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn tells_null_from_a_missing_field() {
        let update = |body| serde_json::from_value::<UpdateAccountRequest>(body).expect("valid");
        assert_eq!(update(json!({})).closing_date, None);
        assert_eq!(
            update(json!({ "closingDate": null })).closing_date,
            Some(None)
        );
        assert!(matches!(
            update(json!({ "closingDate": "2024-06-01" })).closing_date,
            Some(Some(_))
        ));
    }
}
