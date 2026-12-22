//! The tools. Each one is a request to the API; the names are those of the Node app.

use hyper::Method;
use networthdb_contracts::{
    ApplyRulesRequest, BatchTransactionsRequest, CreateAccountRequest, CreateCategoryRequest,
    CreateRuleGroupRequest, CreateRuleRequest, CreateTagRequest, DeleteTransactionsRequest,
    RenameRequest, TransactionInput, UpdateAccountRequest, UpdateRuleGroupRequest,
    UpdateRuleRequest, UpdateTransactionsRequest,
};
use serde_json::{Map, Value, json};

use crate::schema::body;

/// Answers when the job has ended instead of at once.
pub const WAIT_FOR_JOB: &str = "jobs_wait";

const CREATE_RULE: &str = "\
Create a rule in a group. `when` is a trigger {type, ...} or a group {op: \"and\" | \"or\", items: [...]}.

Trigger types and their fields:
- description_{contains, not_contains, is, is_not, starts, ends, matches_regex}: value
- ref_{contains, not_contains, is, is_not, starts, ends, matches_regex}: value
- ref_is_empty, ref_is_set
- amount_{exactly, not, less, less_or_equal, greater, greater_or_equal}: amount; amount_between: min, max
- date_{is, is_not, before, after, on_or_before, on_or_after}: date; date_between: from, to
- date_weekday_is: weekday (Monday is 1); date_month_is: month
- source_account_is, destination_account_is, either_account_is: accountId
- source_account_is_not, destination_account_is_not, either_account_is_not: accountId
- source_account_type_is, destination_account_type_is, either_account_type_is: accountType
- source_is_system, destination_is_system, source_is_instrument, destination_is_instrument
- pair_is_transfer, pair_is_spend, pair_is_income
- category_is, category_is_not: categoryId; subcategory_is, subcategory_is_not: subcategoryId
- has_category, has_no_category, has_any_tag, has_no_tags, has_import, has_no_import
- tag_is, tag_is_not: tagId; import_id_is: importId

`actions` is a list of {type, ...}:
- set_category: categoryId, subcategoryId (optional); clear_category
- add_tag, remove_tag: tagId; set_tags: tagIds; clear_tags
- set_description, append_description, prepend_description, set_ref_no: value; clear_ref_no
- replace_in_description: find, replace
- set_source_account, set_destination_account: accountId
- set_source_system: accountType (unknown, revenue or tumbler)
- set_destination_system: accountType (unknown, expense or tumbler)
- delete_transaction

Try it with rules_test before applying it.";

pub struct Tool {
    pub name: &'static str,
    pub method: Method,
    /// After `/api/v1`. The names in braces are arguments too.
    pub path: &'static str,
    description: &'static str,
    /// Of everything outside the path.
    input: Value,
}

impl Tool {
    pub fn segments(&self) -> impl Iterator<Item = &'static str> {
        self.path.split('/').skip(1)
    }

    /// The name in `{name}`.
    pub fn parameter(segment: &str) -> Option<&str> {
        segment.strip_prefix('{')?.strip_suffix('}')
    }

    /// The first argument that the tool does not take, at any depth.
    pub fn unknown<'a>(&self, arguments: &'a Map<String, Value>) -> Option<&'a str> {
        arguments.iter().find_map(|(name, value)| {
            if self
                .segments()
                .any(|segment| Self::parameter(segment) == Some(name))
            {
                return None;
            }
            match self.input["properties"].get(name) {
                Some(schema) => unknown_field(schema, value),
                None => Some(name.as_str()),
            }
        })
    }

    /// As `tools/list` shows it.
    pub fn definition(&self) -> Value {
        let parameters: Vec<&str> = self.segments().filter_map(Self::parameter).collect();
        let mut properties: Map<String, Value> = parameters
            .iter()
            .map(|name| ((*name).to_owned(), json!({ "type": "string" })))
            .collect();
        if let Value::Object(input) = self.input["properties"].clone() {
            properties.extend(input);
        }
        let mut required: Vec<Value> = parameters.into_iter().map(Value::from).collect();
        if let Value::Array(names) = self.input["required"].clone() {
            required.extend(names);
        }
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
            "annotations": {
                "readOnlyHint": self.method == Method::GET,
                "destructiveHint": self.method != Method::GET && !self.name.ends_with("_create"),
                "openWorldHint": false,
            },
        })
    }
}

/// A schema without `properties` takes any field, such as the condition of a rule.
fn unknown_field<'a>(schema: &Value, value: &'a Value) -> Option<&'a str> {
    match value {
        Value::Array(items) => items
            .iter()
            .find_map(|item| unknown_field(&schema["items"], item)),
        Value::Object(fields) => {
            let known = schema["properties"].as_object()?;
            fields.iter().find_map(|(name, value)| {
                known
                    .get(name)
                    .map_or(Some(name.as_str()), |schema| unknown_field(schema, value))
            })
        }
        _ => None,
    }
}

fn tool(
    name: &'static str,
    method: Method,
    path: &'static str,
    input: Value,
    description: &'static str,
) -> Tool {
    Tool {
        name,
        method,
        path,
        description,
        input,
    }
}

fn optional(properties: Value) -> Value {
    json!({ "properties": properties })
}

fn transaction_filters() -> Value {
    json!({
        "from": { "type": "string", "format": "date", "description": "With `to`." },
        "to": { "type": "string", "format": "date" },
        "word": { "type": "string", "description": "Part of the description." },
        "categoryId": { "type": "string" },
        "subcategoryId": { "type": "string" },
        "tagId": { "type": "string" },
        "sourceAccountId": { "type": "string" },
        "destinationAccountId": { "type": "string" },
        "amountMin": { "type": "integer" },
        "amountMax": { "type": "integer" },
    })
}

pub fn tools() -> Vec<Tool> {
    [accounts(), transactions(), taxonomy(), rules(), reference()]
        .into_iter()
        .flatten()
        .collect()
}

fn accounts() -> Vec<Tool> {
    let filters = json!({
        "accountType": {
            "type": "string",
            "enum": ["bank", "credit_card", "loan", "stocks", "bonds", "mutual_funds"],
        },
        "status": { "type": "string", "enum": ["all", "open", "closed"] },
        "q": { "type": "string", "description": "Part of the label or the bank." },
        "sort": { "type": "string", "enum": ["label", "accountType", "currentBalance"] },
        "direction": { "type": "string", "enum": ["asc", "desc"] },
    });
    vec![
        tool(
            "accounts_list",
            Method::GET,
            "/accounts",
            optional(filters),
            "List accounts with their current balance.",
        ),
        tool(
            "accounts_get",
            Method::GET,
            "/accounts/{id}",
            Value::Null,
            "Get one account with its mail and statement rules.",
        ),
        tool(
            "accounts_create",
            Method::POST,
            "/accounts",
            body::<CreateAccountRequest>(),
            "Create an account. `passwords` open its statement files.",
        ),
        tool(
            "accounts_patch",
            Method::PATCH,
            "/accounts/{id}",
            body::<UpdateAccountRequest>(),
            "Change an account. Fields left out keep their value.",
        ),
        tool(
            "accounts_delete",
            Method::DELETE,
            "/accounts/{id}",
            Value::Null,
            "Delete an account with its transactions and statements. This cannot be undone.",
        ),
        tool(
            "accounts_banks",
            Method::GET,
            "/accounts/banks",
            Value::Null,
            "List the banks whose statements can be read, with their variants.",
        ),
        tool(
            "accounts_system",
            Method::GET,
            "/accounts/system",
            Value::Null,
            "List the system accounts, the other side of income and spending: unknown, revenue, expense and tumbler.",
        ),
        tool(
            "accounts_metadata",
            Method::GET,
            "/accounts/{id}/statements",
            Value::Null,
            "List the statements of an account, the months they cover and the gaps between them.",
        ),
        tool(
            "statements_sync",
            Method::POST,
            "/accounts/{id}/statements/sync",
            Value::Null,
            "Start a job that fetches the statements of an account from mail. Follow it with jobs_wait.",
        ),
    ]
}

fn transactions() -> Vec<Tool> {
    let mut paged = transaction_filters();
    paged["limit"] = json!({ "type": "integer", "minimum": 1, "maximum": 10000, "default": 100 });
    paged["offset"] = json!({ "type": "integer", "minimum": 0 });
    vec![
        tool(
            "transactions_list",
            Method::GET,
            "/accounts/{id}/transactions",
            optional(paged),
            "List the transactions of an account, newest first. `total` counts all that match.",
        ),
        tool(
            "transactions_create",
            Method::POST,
            "/accounts/{id}/transactions",
            body::<TransactionInput>(),
            "Add one transaction. The answer is null when a rule deleted it.",
        ),
        tool(
            "transactions_patch",
            Method::PUT,
            "/accounts/{id}/transactions/{transactionId}",
            body::<TransactionInput>(),
            "Replace one transaction. Fields left out are cleared, so send all of them.",
        ),
        tool(
            "transactions_delete",
            Method::DELETE,
            "/accounts/{id}/transactions/{transactionId}",
            Value::Null,
            "Delete one transaction.",
        ),
        tool(
            "transactions_batch",
            Method::POST,
            "/accounts/{id}/transactions/batch",
            body::<BatchTransactionsRequest>(),
            "Add many transactions to an import from transactions_import_create.",
        ),
        tool(
            "transactions_bulk",
            Method::PUT,
            "/accounts/{id}/transactions/batch",
            body::<UpdateTransactionsRequest>(),
            "Replace many transactions. Fields left out are cleared, so send all of them.",
        ),
        tool(
            "transactions_bulk_delete",
            Method::POST,
            "/accounts/{id}/transactions/batch/delete",
            body::<DeleteTransactionsRequest>(),
            "Delete many transactions.",
        ),
        tool(
            "transactions_summary",
            Method::GET,
            "/accounts/{id}/transactions/summary",
            optional(transaction_filters()),
            "Opening and closing balance, credits, debits and count of a date range.",
        ),
        tool(
            "transactions_balance",
            Method::GET,
            "/accounts/{id}/transactions/balance",
            json!({
                "properties": { "on": { "type": "string", "format": "date" } },
                "required": ["on"],
            }),
            "The balance of an account at the end of a day.",
        ),
        tool(
            "transactions_import_create",
            Method::POST,
            "/accounts/{id}/transaction-imports",
            Value::Null,
            "Create an empty import, a batch of transactions that can be deleted as one.",
        ),
        tool(
            "transactions_import_delete",
            Method::DELETE,
            "/accounts/{id}/transaction-imports/{importId}",
            Value::Null,
            "Delete an import with its transactions.",
        ),
    ]
}

fn taxonomy() -> Vec<Tool> {
    vec![
        tool(
            "categories_list",
            Method::GET,
            "/categories",
            optional(json!({
                "q": { "type": "string", "description": "Part of the name." },
                "parentId": { "type": "string", "description": "Only its subcategories." },
            })),
            "List categories and subcategories. A subcategory has a `parentId`.",
        ),
        tool(
            "categories_create",
            Method::POST,
            "/categories",
            body::<CreateCategoryRequest>(),
            "Create a category or, with `parentId`, a subcategory.",
        ),
        tool(
            "categories_patch",
            Method::PATCH,
            "/categories/{id}",
            body::<RenameRequest>(),
            "Rename a category.",
        ),
        tool(
            "categories_delete",
            Method::DELETE,
            "/categories/{id}",
            Value::Null,
            "Delete a category with its subcategories. Transactions lose it.",
        ),
        tool(
            "tags_list",
            Method::GET,
            "/tags",
            optional(json!({ "q": { "type": "string", "description": "Part of the name." } })),
            "List tags.",
        ),
        tool(
            "tags_create",
            Method::POST,
            "/tags",
            body::<CreateTagRequest>(),
            "Create a tag.",
        ),
        tool(
            "tags_patch",
            Method::PATCH,
            "/tags/{id}",
            body::<RenameRequest>(),
            "Rename a tag.",
        ),
        tool(
            "tags_delete",
            Method::DELETE,
            "/tags/{id}",
            Value::Null,
            "Delete a tag. Transactions lose it.",
        ),
    ]
}

fn rules() -> Vec<Tool> {
    vec![
        tool(
            "rule_groups_list",
            Method::GET,
            "/rule-groups",
            Value::Null,
            "List rule groups in the order they run.",
        ),
        tool(
            "rule_groups_get",
            Method::GET,
            "/rule-groups/{id}",
            Value::Null,
            "Get one rule group.",
        ),
        tool(
            "rule_groups_create",
            Method::POST,
            "/rule-groups",
            body::<CreateRuleGroupRequest>(),
            "Create a rule group.",
        ),
        tool(
            "rule_groups_patch",
            Method::PATCH,
            "/rule-groups/{id}",
            body::<UpdateRuleGroupRequest>(),
            "Change a rule group. Fields left out keep their value.",
        ),
        tool(
            "rule_groups_delete",
            Method::DELETE,
            "/rule-groups/{id}",
            Value::Null,
            "Delete a rule group with its rules.",
        ),
        tool(
            "rule_groups_apply",
            Method::POST,
            "/rule-groups/{id}/apply",
            body::<ApplyRulesRequest>(),
            "Run a rule group on existing transactions: all of them without a filter. Use `dryRun` first.",
        ),
        tool(
            "rules_list",
            Method::GET,
            "/rules",
            json!({
                "properties": { "groupId": { "type": "string" } },
                "required": ["groupId"],
            }),
            "List the rules of a group in the order they run.",
        ),
        tool(
            "rules_get",
            Method::GET,
            "/rules/{id}",
            Value::Null,
            "Get one rule.",
        ),
        tool(
            "rules_create",
            Method::POST,
            "/rules",
            body::<CreateRuleRequest>(),
            CREATE_RULE,
        ),
        tool(
            "rules_patch",
            Method::PATCH,
            "/rules/{id}",
            body::<UpdateRuleRequest>(),
            "Change a rule. Fields left out keep their value. rules_create describes `when` and `actions`.",
        ),
        tool(
            "rules_delete",
            Method::DELETE,
            "/rules/{id}",
            Value::Null,
            "Delete a rule.",
        ),
        tool(
            "rules_test",
            Method::POST,
            "/rules/{id}/test",
            body::<TransactionInput>(),
            "Show what a rule would do to a made-up transaction. Changes nothing.",
        ),
        tool(
            "rules_apply",
            Method::POST,
            "/rules/{id}/apply",
            body::<ApplyRulesRequest>(),
            "Run one rule on existing transactions: all of them without a filter. Use `dryRun` first.",
        ),
    ]
}

fn reference() -> Vec<Tool> {
    vec![
        tool(
            "dashboard_get",
            Method::GET,
            "/dashboard",
            optional(json!({
                "from": { "type": "string", "format": "date", "description": "With `to`." },
                "to": { "type": "string", "format": "date" },
            })),
            "Income, spending by category and account, and net worth of a date range over all accounts.",
        ),
        tool(
            "jobs_list",
            Method::GET,
            "/jobs",
            Value::Null,
            "List the jobs that fetch statements from mail.",
        ),
        tool(
            "jobs_get",
            Method::GET,
            "/jobs/{id}",
            Value::Null,
            "Get one job.",
        ),
        tool(
            "jobs_cancel",
            Method::POST,
            "/jobs/{id}/cancel",
            Value::Null,
            "Cancel a job.",
        ),
        tool(
            WAIT_FOR_JOB,
            Method::GET,
            "/jobs/{id}",
            Value::Null,
            "Wait up to 30 seconds for a job to end and get it. Call it again while its status is queued or running.",
        ),
        tool(
            "credit_cards_catalog_list",
            Method::GET,
            "/credit-cards/catalog",
            optional(json!({ "tag": { "type": "string" } })),
            "List the credit cards whose benefits are known.",
        ),
        tool(
            "credit_cards_catalog_get",
            Method::GET,
            "/credit-cards/catalog/{bank}/{variant}",
            Value::Null,
            "Get everything a credit card offers.",
        ),
        tool(
            "credit_cards_catalog_bulk",
            Method::GET,
            "/credit-cards/catalog/bulk",
            Value::Null,
            "Get everything all credit cards offer. This is long; credit_cards_benefits_get compares one benefit.",
        ),
        tool(
            "credit_cards_benefits_get",
            Method::GET,
            "/credit-cards/benefits/{slot}",
            Value::Null,
            "Compare one benefit, such as `fees.joining`, across all credit cards.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use networthdb_core::domains::rules::entities::{Condition, parse_actions};

    use super::*;

    const ID: &str = "0190a0a0-0000-7000-8000-000000000000";

    /// `a_{b, c}: x` is `a_b: x` and `a_c: x`.
    fn types(line: &str) -> Vec<String> {
        let names = line.split(':').next().unwrap_or_default();
        match names.split_once('{') {
            Some((prefix, rest)) => rest
                .trim_end_matches('}')
                .split(", ")
                .map(|name| format!("{prefix}{name}"))
                .collect(),
            None => names.split(", ").map(str::to_owned).collect(),
        }
    }

    #[test]
    fn the_described_rule_parts_exist() {
        let fields = json!({
            "value": "a", "amount": 1, "min": 1, "max": 2, "date": "2024-06-01",
            "from": "2024-06-01", "to": "2024-06-02", "weekday": 1, "month": 1,
            "accountId": ID, "accountType": "unknown", "categoryId": ID, "subcategoryId": ID,
            "tagId": ID, "tagIds": [ID], "importId": ID, "find": "a", "replace": "b",
        });
        let part = |name: &str| {
            let mut part = fields.clone();
            part["type"] = json!(name);
            part
        };
        let (triggers, actions) = CREATE_RULE.split_once("`actions`").expect("both");
        let lines = |text: &'static str| {
            text.lines()
                .filter_map(|line| line.strip_prefix("- "))
                .flat_map(|line| line.split("; "))
                .flat_map(types)
        };
        let mut count = 0;
        for name in lines(triggers) {
            Condition::parse(&part(&name)).unwrap_or_else(|error| panic!("{name}: {error}"));
            count += 1;
        }
        assert_eq!(count, 61);
        for name in lines(actions) {
            parse_actions(&json!([part(&name)])).unwrap_or_else(|error| panic!("{name}: {error}"));
        }
    }

    fn one(name: &str) -> Map<String, Value> {
        Map::from_iter([(name.to_owned(), Value::Null)])
    }

    #[test]
    fn definitions_have_unique_names_and_know_their_arguments() {
        let tools = tools();
        let mut names: Vec<_> = tools.iter().map(|tool| tool.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), tools.len());
        for tool in tools {
            let schema = &tool.definition()["inputSchema"];
            for name in schema["required"].as_array().expect("names") {
                let name = name.as_str().expect("name");
                assert!(
                    schema["properties"][name].is_object(),
                    "{} {name}",
                    tool.name
                );
                assert_eq!(tool.unknown(&one(name)), None);
            }
            assert_eq!(tool.unknown(&one("dryrun")), Some("dryrun"));
        }
    }
}
