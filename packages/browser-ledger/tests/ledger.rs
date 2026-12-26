use serde_json::{Value, json};

use networthdb_browser_ledger::BrowserLedger;

const BANK: &str = "10000000-0000-0000-0000-000000000001";
const EXPENSE: &str = "10000000-0000-0000-0000-000000000002";
const REVENUE: &str = "10000000-0000-0000-0000-000000000003";
const CATEGORY: &str = "10000000-0000-0000-0000-000000000004";
const TAG: &str = "10000000-0000-0000-0000-000000000005";

fn row(number: u32, day: u32, amount: i64, source: &str, destination: &str) -> Value {
    json!({
        "id": format!("00000000-0000-0000-0000-{number:012x}"),
        "date": format!("2024-06-{day:02}"),
        "amount": amount,
        "sourceAccountId": source,
        "destinationAccountId": destination,
        "description": "Reimbursement",
        "refNo": null,
        "categoryId": null,
        "subcategoryId": null,
        "tagIds": [],
        "importId": null,
        "createdAt": "2024-01-01T00:00:00Z",
        "updatedAt": "2024-01-01T00:00:00Z"
    })
}

fn ledger(rows: Vec<Value>) -> BrowserLedger {
    BrowserLedger::new(
        &json!({
            "accounts": {(BANK): "bank", (EXPENSE): "expense", (REVENUE): "revenue"},
            "transactions": rows,
        })
        .to_string(),
    )
    .expect("ledger")
}

fn parse(text: Result<String, String>) -> Value {
    serde_json::from_str(&text.expect("query result")).expect("JSON")
}

#[test]
fn uses_ledger_read_semantics_on_a_snapshot() {
    let mut meal = row(1, 2, 150, BANK, EXPENSE);
    meal["description"] = json!("Été 100%");
    meal["categoryId"] = json!(CATEGORY);
    meal["tagIds"] = json!([TAG]);
    let mut other = row(2, 4, 200, BANK, EXPENSE);
    other["description"] = json!("Été 100 trays");
    let ledger = ledger(vec![
        meal.clone(),
        other,
        row(3, 3, 75, REVENUE, BANK),
        row(4, 4, 25, REVENUE, BANK),
    ]);

    let page = parse(ledger.list("{}", 1, 1));
    assert_eq!(page["total"], 4);
    assert_eq!(page["items"][0]["id"], row(2, 4, 200, BANK, EXPENSE)["id"]);

    let filter = json!({
        "accountId": BANK, "counterpartAccountId": EXPENSE,
        "range": {"from": "2024-06-02", "to": "2024-06-04"},
        "word": "ÉTÉ 100%", "categoryId": CATEGORY, "tagId": TAG,
        "amountMin": 150, "amountMax": 200,
    });
    let matches = parse(ledger.list(&filter.to_string(), 50, 0));
    assert_eq!(matches["total"], 1);
    assert_eq!(matches["items"][0]["id"], meal["id"]);
    assert_eq!(
        parse(ledger.list(r#"{"uncategorizedSpend":true}"#, 50, 0))["total"],
        1
    );
    assert_eq!(ledger.balance(BANK, "2024-06-03").as_deref(), Ok("-75"));
    let summary = parse(ledger.summary(BANK, &filter.to_string(), "2024-06-05"));
    assert_eq!(
        summary,
        json!({
            "from": "2024-06-02", "to": "2024-06-04", "opening": "0", "closing": "-250",
            "amountCredit": "0", "amountDebit": "150", "transactionCount": 1,
        })
    );
}

#[test]
fn keeps_totals_exact_beyond_the_javascript_integer_range() {
    let rows = (1..=10)
        .map(|number| row(number, 2, 1_000_000_000_000_000, REVENUE, BANK))
        .collect();
    let ledger = ledger(rows);
    assert_eq!(
        ledger.balance(BANK, "2024-06-02").as_deref(),
        Ok("10000000000000000")
    );
    let summary = parse(ledger.summary(BANK, "{}", "2024-06-01"));
    assert_eq!(summary["amountCredit"], "10000000000000000");
    assert_eq!(summary["closing"], "0");
    assert_eq!(summary["from"], "2024-06-01");
    assert!(ledger.list("{}", 10001, 0).is_err());
    assert!(
        ledger
            .list(r#"{"amountMin":2,"amountMax":1}"#, 1, 0)
            .is_err()
    );
}
