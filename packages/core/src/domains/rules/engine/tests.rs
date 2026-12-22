//! The cases of the Node app's rule catalog (`rule-matcher-catalog-cases.ts` on `v1`).

use jiff::Timestamp;
use serde_json::{Value, json};

use super::*;
use crate::domains::accounts::entities::{Account, AccountDraft, AccountSecrets};
use crate::domains::rules::entities::{RuleGroupInput, RuleInput, parse_actions};
use crate::domains::taxonomy::entities::{Category, Tag};
use crate::shared::types::UserId;

const USER: UserId = UserId::new(Uuid::from_u128(0x1));
const BANK: Uuid = Uuid::from_u128(0x2);
const LOAN: Uuid = Uuid::from_u128(0x3);
const UNKNOWN: Uuid = Uuid::from_u128(0x4);
const EXPENSE: Uuid = Uuid::from_u128(0x5);
const REVENUE: Uuid = Uuid::from_u128(0x6);
const CATEGORY: Uuid = Uuid::from_u128(0x7);
const SUBCATEGORY: Uuid = Uuid::from_u128(0x8);
const TAG: Uuid = Uuid::from_u128(0x9);
const IMPORT: Uuid = Uuid::from_u128(0xa);
const NOWHERE: Uuid = Uuid::from_u128(0xf);

type Edit = fn(&mut Transaction);

fn account(id: Uuid, account_type: AccountType) -> Account {
    let now = Timestamp::UNIX_EPOCH;
    let opening_date = jiff::civil::date(2020, 1, 1);
    let account = if account_type.is_system() {
        Account::system(USER, account_type, now, opening_date)
    } else {
        let draft = AccountDraft {
            account_type,
            bank: account_type.to_string(),
            variant: None,
            opening_date,
            closing_date: None,
            secrets: AccountSecrets {
                account_number: "1111".to_owned(),
                ..AccountSecrets::default()
            },
        };
        Account::new(USER, draft, now).expect("account")
    };
    Account { id, ..account }
}

fn context() -> RuleContext {
    let now = Timestamp::UNIX_EPOCH;
    let category = |id, parent, name| Category {
        id,
        ..Category::new(USER, parent, name, now).expect("category")
    };
    let tag = Tag {
        id: TAG,
        ..Tag::new(USER, "trip", now).expect("tag")
    };
    RuleContext {
        accounts: AccountDirectory::new(vec![
            account(BANK, AccountType::Bank),
            account(LOAN, AccountType::Loan),
            account(UNKNOWN, AccountType::Unknown),
            account(EXPENSE, AccountType::Expense),
            account(REVENUE, AccountType::Revenue),
        ]),
        taxonomy: TaxonomyDirectory::new(
            vec![
                category(CATEGORY, None, "Food"),
                category(SUBCATEGORY, Some(CATEGORY), "Dining"),
            ],
            vec![tag],
        ),
    }
}

/// A coffee of 100.00 paid from the bank account on Saturday 2024-06-15.
fn spend(edit: Edit) -> Transaction {
    let input = TransactionInput {
        date: jiff::civil::date(2024, 6, 15),
        amount: 10_000,
        source_account_id: BANK,
        destination_account_id: UNKNOWN,
        description: "Coffee Shop".to_owned(),
        ref_no: Some("REF123".to_owned()),
        category_id: None,
        subcategory_id: None,
        tag_ids: Vec::new(),
    };
    let mut transaction =
        Transaction::new(USER, input, None, Timestamp::UNIX_EPOCH).expect("transaction");
    edit(&mut transaction);
    transaction
}

fn same(_: &mut Transaction) {}

fn income(transaction: &mut Transaction) {
    transaction.values.source_account_id = REVENUE;
    transaction.values.destination_account_id = BANK;
}

fn transfer(transaction: &mut Transaction) {
    transaction.values.destination_account_id = LOAN;
}

fn from_loan(transaction: &mut Transaction) {
    transaction.values.source_account_id = LOAN;
}

fn to_expense(transaction: &mut Transaction) {
    transaction.values.destination_account_id = EXPENSE;
}

fn categorized(transaction: &mut Transaction) {
    transaction.values.category_id = Some(CATEGORY);
    transaction.values.subcategory_id = Some(SUBCATEGORY);
}

fn tagged(transaction: &mut Transaction) {
    transaction.values.tag_ids = vec![TAG];
}

fn imported(transaction: &mut Transaction) {
    transaction.import_id = Some(IMPORT);
}

fn no_ref(transaction: &mut Transaction) {
    transaction.values.ref_no = None;
}

fn fires_on(when: &Value, transaction: &Transaction) -> bool {
    let condition = Condition::parse(when).expect("valid condition");
    matches(&condition, transaction, &context())
}

/// Each trigger with a transaction it fires on and one it does not.
#[expect(clippy::too_many_lines, reason = "one line per trigger of the catalog")]
fn catalog() -> Vec<(Value, Edit, Edit)> {
    macro_rules! with {
        ($field:ident = $value:expr) => {
            |transaction| transaction.values.$field = $value
        };
    }
    let text = |kind: &str, value: &str| json!({"type": kind, "value": value});
    let amount = |kind: &str, amount: i64| json!({"type": kind, "amount": amount});
    let date = |kind: &str, date: &str| json!({"type": kind, "date": date});
    let on = |kind: &str, field: &str, id: Uuid| json!({"type": kind, field: id});
    let kind = |kind: &str, account: &str| json!({"type": kind, "accountType": account});
    let plain = |kind: &str| json!({"type": kind});
    vec![
        (
            text("description_contains", "coffee"),
            same,
            with!(description = "Groceries".to_owned()),
        ),
        (
            text("description_not_contains", "xyz"),
            same,
            with!(description = "xyz shop".to_owned()),
        ),
        (
            text("description_is", "coffee shop"),
            same,
            with!(description = "Tea House".to_owned()),
        ),
        (
            text("description_is_not", "Other"),
            same,
            with!(description = "Other".to_owned()),
        ),
        (
            text("description_starts", "coffee"),
            same,
            with!(description = "Buy Coffee".to_owned()),
        ),
        (
            text("description_ends", "shop"),
            same,
            with!(description = "Shop Coffee".to_owned()),
        ),
        (
            text("description_matches_regex", "coffee.*shop"),
            same,
            with!(description = "Tea House".to_owned()),
        ),
        (
            text("ref_contains", "ref"),
            same,
            with!(ref_no = Some("ABC".to_owned())),
        ),
        (
            text("ref_not_contains", "zzz"),
            no_ref,
            with!(ref_no = Some("zzz".to_owned())),
        ),
        (
            text("ref_is", "REF123"),
            same,
            with!(ref_no = Some("REF124".to_owned())),
        ),
        (
            text("ref_is_not", "OTHER"),
            no_ref,
            with!(ref_no = Some("OTHER".to_owned())),
        ),
        (
            text("ref_starts", "ref"),
            same,
            with!(ref_no = Some("XREF".to_owned())),
        ),
        (
            text("ref_ends", "123"),
            same,
            with!(ref_no = Some("1230".to_owned())),
        ),
        (
            text("ref_matches_regex", "REF\\d+"),
            same,
            with!(ref_no = Some("NOPE".to_owned())),
        ),
        (plain("ref_is_empty"), no_ref, same),
        (plain("ref_is_set"), same, no_ref),
        (
            amount("amount_exactly", 10_000),
            same,
            with!(amount = 9_999),
        ),
        (amount("amount_not", 1), same, with!(amount = 1)),
        (amount("amount_less", 20_000), same, with!(amount = 20_000)),
        (
            amount("amount_less_or_equal", 10_000),
            same,
            with!(amount = 10_001),
        ),
        (amount("amount_greater", 5_000), same, with!(amount = 5_000)),
        (
            amount("amount_greater_or_equal", 10_000),
            same,
            with!(amount = 9_999),
        ),
        (
            json!({"type": "amount_between", "min": 5_000, "max": 15_000}),
            same,
            with!(amount = 15_001),
        ),
        (
            date("date_is", "2024-06-15"),
            same,
            with!(date = jiff::civil::date(2024, 6, 16)),
        ),
        (
            date("date_is_not", "2024-01-01"),
            same,
            with!(date = jiff::civil::date(2024, 1, 1)),
        ),
        (
            date("date_before", "2024-07-01"),
            same,
            with!(date = jiff::civil::date(2024, 7, 1)),
        ),
        (
            date("date_after", "2024-06-01"),
            same,
            with!(date = jiff::civil::date(2024, 6, 1)),
        ),
        (
            date("date_on_or_before", "2024-06-15"),
            same,
            with!(date = jiff::civil::date(2024, 6, 16)),
        ),
        (
            date("date_on_or_after", "2024-06-15"),
            same,
            with!(date = jiff::civil::date(2024, 6, 14)),
        ),
        (
            json!({"type": "date_between", "from": "2024-06-01", "to": "2024-06-30"}),
            same,
            with!(date = jiff::civil::date(2024, 7, 1)),
        ),
        (
            json!({"type": "date_weekday_is", "weekday": 6}),
            same,
            with!(date = jiff::civil::date(2024, 6, 17)),
        ),
        (
            json!({"type": "date_month_is", "month": 6}),
            same,
            with!(date = jiff::civil::date(2024, 7, 1)),
        ),
        (on("source_account_is", "accountId", BANK), same, from_loan),
        (
            on("source_account_is_not", "accountId", LOAN),
            same,
            from_loan,
        ),
        (
            on("destination_account_is", "accountId", UNKNOWN),
            same,
            to_expense,
        ),
        (
            on("destination_account_is_not", "accountId", EXPENSE),
            same,
            to_expense,
        ),
        (
            on("either_account_is", "accountId", UNKNOWN),
            same,
            to_expense,
        ),
        (
            on("either_account_is_not", "accountId", LOAN),
            same,
            from_loan,
        ),
        (kind("source_account_type_is", "bank"), same, from_loan),
        (
            kind("destination_account_type_is", "unknown"),
            same,
            to_expense,
        ),
        (kind("either_account_type_is", "expense"), to_expense, same),
        (plain("source_is_system"), income, same),
        (plain("destination_is_system"), same, transfer),
        (plain("source_is_instrument"), same, income),
        (plain("destination_is_instrument"), income, same),
        (plain("pair_is_transfer"), transfer, same),
        (plain("pair_is_spend"), same, transfer),
        (plain("pair_is_income"), income, same),
        (on("category_is", "categoryId", CATEGORY), categorized, same),
        (
            on("category_is_not", "categoryId", CATEGORY),
            same,
            categorized,
        ),
        (plain("has_category"), categorized, same),
        (plain("has_no_category"), same, categorized),
        (
            on("subcategory_is", "subcategoryId", SUBCATEGORY),
            categorized,
            same,
        ),
        (
            on("subcategory_is_not", "subcategoryId", SUBCATEGORY),
            same,
            categorized,
        ),
        (on("tag_is", "tagId", TAG), tagged, same),
        (on("tag_is_not", "tagId", TAG), same, tagged),
        (plain("has_no_tags"), same, tagged),
        (plain("has_any_tag"), tagged, same),
        (plain("has_import"), imported, same),
        (plain("has_no_import"), same, imported),
        (on("import_id_is", "importId", IMPORT), imported, same),
    ]
}

#[test]
fn every_trigger_of_the_catalog() {
    let catalog = catalog();
    assert_eq!(catalog.len(), 61);
    for (trigger, hit, miss) in catalog {
        assert!(fires_on(&trigger, &spend(hit)), "{trigger} should fire");
        assert!(
            !fires_on(&trigger, &spend(miss)),
            "{trigger} should not fire"
        );
    }
}

#[test]
fn groups_combine_triggers() {
    let coffee = json!({"type": "description_contains", "value": "COFFEE"});
    let cheap = json!({"type": "amount_exactly", "amount": 1});
    let group = |operator: &str, items: Vec<Value>| json!({"op": operator, "items": items});
    let both = group("and", vec![coffee.clone(), cheap.clone()]);
    let transaction = spend(same);
    assert!(!fires_on(&both, &transaction));
    assert!(fires_on(
        &group("or", vec![cheap, coffee.clone()]),
        &transaction
    ));
    assert!(fires_on(&group("or", vec![both, coffee]), &transaction));
}

fn act(edit: Edit, actions: Value) -> Walked {
    let mut walked = Walked {
        transaction: spend(edit),
        matched: true,
        deleted: false,
        warnings: Vec::new(),
    };
    walked.apply(&parse_actions(&actions).expect("valid actions"), &context());
    walked
}

#[test]
fn actions_change_the_transaction() {
    let values = |edit, actions| {
        let walked = act(edit, actions);
        assert_eq!(walked.warnings, [""; 0]);
        walked.transaction.values
    };
    let set =
        json!([{"type": "set_category", "categoryId": CATEGORY, "subcategoryId": SUBCATEGORY}]);
    assert_eq!(values(same, set).subcategory_id, Some(SUBCATEGORY));
    let cleared = values(categorized, json!([{"type": "clear_category"}]));
    assert_eq!((cleared.category_id, cleared.subcategory_id), (None, None));

    let add = json!({"type": "add_tag", "tagId": TAG});
    assert_eq!(values(same, json!([add, add])).tag_ids, [TAG]);
    let remove = json!([{"type": "remove_tag", "tagId": TAG}]);
    assert!(values(tagged, remove.clone()).tag_ids.is_empty());
    assert!(values(same, remove).tag_ids.is_empty());
    assert!(
        values(tagged, json!([{"type": "clear_tags"}]))
            .tag_ids
            .is_empty()
    );
    let set = json!([{"type": "set_tags", "tagIds": [TAG]}]);
    assert_eq!(values(same, set).tag_ids, [TAG]);

    let text = json!([
        {"type": "set_description", "value": "New"},
        {"type": "append_description", "value": "note"},
        {"type": "prepend_description", "value": "pre"},
        {"type": "replace_in_description", "find": "new", "replace": "$0LD"},
    ]);
    assert_eq!(values(same, text).description, "pre $0LD note");

    let ref_no = json!([{"type": "set_ref_no", "value": "X1"}]);
    assert_eq!(values(same, ref_no).ref_no.as_deref(), Some("X1"));
    assert_eq!(values(same, json!([{"type": "clear_ref_no"}])).ref_no, None);
}

#[test]
fn actions_move_the_transaction_between_accounts() {
    let to = json!([{"type": "set_destination_account", "accountId": EXPENSE}]);
    let system = json!([{"type": "set_destination_system", "accountType": "expense"}]);
    for actions in [to, system] {
        let walked = act(same, actions);
        assert_eq!(walked.transaction.values.destination_account_id, EXPENSE);
    }
    let from = json!([{"type": "set_source_account", "accountId": UNKNOWN}]);
    let system = json!([{"type": "set_source_system", "accountType": "unknown"}]);
    for actions in [from, system] {
        let walked = act(income, actions);
        assert_eq!(walked.transaction.values.source_account_id, UNKNOWN);
    }
}

#[test]
fn actions_that_cannot_run_warn() {
    for (actions, warning) in [
        (
            json!([{"type": "set_category", "categoryId": NOWHERE}]),
            "Category was not found.",
        ),
        (
            json!([{"type": "set_category", "categoryId": SUBCATEGORY}]),
            "Category is invalid.",
        ),
        (
            json!([{"type": "add_tag", "tagId": NOWHERE}]),
            "Tag was not found.",
        ),
        (
            json!([{"type": "set_destination_account", "accountId": NOWHERE}]),
            "Account was not found.",
        ),
        (
            json!([{"type": "set_destination_account", "accountId": BANK}]),
            "Account pair is invalid.",
        ),
        (
            json!([{"type": "set_source_account", "accountId": REVENUE}]),
            "Account pair is invalid.",
        ),
        (
            json!([{"type": "set_destination_system", "accountType": "tumbler"}]),
            "System account was not found.",
        ),
        (
            json!([{"type": "replace_in_description", "find": "coffee shop"}]),
            "Validation failed.",
        ),
    ] {
        let walked = act(same, actions.clone());
        assert_eq!(walked.warnings, [warning], "{actions}");
        assert_eq!(walked.transaction.values, spend(same).values, "{actions}");
    }
}

fn group(id: u128, edit: fn(&mut RuleGroupInput)) -> RuleGroup {
    let mut values = RuleGroupInput {
        title: "Group".to_owned(),
        description: None,
        sort_order: 0,
        active: true,
    };
    edit(&mut values);
    RuleGroup {
        id: Uuid::from_u128(id),
        ..RuleGroup::new(USER, values, Timestamp::UNIX_EPOCH).expect("group")
    }
}

fn rule(group: u128, actions: Value, edit: fn(&mut RuleInput)) -> Rule {
    let mut values = RuleInput {
        title: "Rule".to_owned(),
        description: None,
        sort_order: 0,
        active: true,
        stop_processing: false,
        run_on_create: true,
        when: Condition::parse(&json!({"type": "has_no_category"})).expect("condition"),
        actions: parse_actions(&actions).expect("actions"),
    };
    edit(&mut values);
    Rule::new(USER, Uuid::from_u128(group), values, Timestamp::UNIX_EPOCH).expect("rule")
}

fn append(text: &str) -> Value {
    json!([{"type": "append_description", "value": text}])
}

fn walk(groups: Vec<RuleGroup>, rules: Vec<Rule>) -> Walked {
    RuleSet::new(groups, rules).walk(spend(same), &context())
}

#[test]
fn rules_run_in_their_order() {
    let walked = walk(
        vec![group(1, |group| group.sort_order = 2), group(2, |_| {})],
        vec![
            rule(1, append("Last"), |_| {}),
            rule(2, append("Late"), |rule| rule.sort_order = 10),
            rule(2, append("Early"), |_| {}),
        ],
    );
    assert_eq!(
        walked.transaction.values.description,
        "Coffee Shop Early Late Last"
    );
}

#[test]
fn stop_processing_and_deletion_skip_later_rules() {
    let later = || rule(2, append("miss"), |rule| rule.sort_order = 1);
    let stops = rule(1, append("hit"), |rule| rule.stop_processing = true);
    let groups = || vec![group(1, |_| {}), group(2, |group| group.sort_order = 1)];
    let walked = walk(groups(), vec![stops, later()]);
    assert_eq!(walked.transaction.values.description, "Coffee Shop hit");

    let deletes = rule(1, json!([{"type": "delete_transaction"}]), |_| {});
    let walked = walk(groups(), vec![deletes, later()]);
    assert!(walked.deleted && walked.matched);
}

#[test]
fn inactive_groups_and_rules_are_skipped() {
    let walked = walk(
        vec![group(1, |group| group.active = false), group(2, |_| {})],
        vec![
            rule(1, append("bad"), |_| {}),
            rule(2, append("off"), |rule| rule.active = false),
            rule(2, append("good"), |_| {}),
        ],
    );
    assert_eq!(walked.transaction.values.description, "Coffee Shop good");
}
