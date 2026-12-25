//! Compares every reader with what the Node app read from the same made-up statements.

use std::fs;
use std::path::Path;

use jiff::ToSpan;
use networthdb_core::domains::statements::period::Period;
use serde_json::{Map, Value, json};

use crate::banks::{Parsed, find};

#[test]
fn reads_every_fixture_like_the_node_app() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let read = |name: &str| fs::read_to_string(folder.join(name)).expect(name);
    let expected: Map<String, Value> =
        serde_json::from_str(&read("expected.json")).expect("valid JSON");
    assert_eq!(expected.len(), 69);
    for (name, expected) in &expected {
        let mut path = name.split('/');
        let variant = find(path.next().expect("a bank"), path.next()).expect(name);
        let layout = variant.layout.expect("a card with a layout");
        let mut text = read(name);
        if !name.ends_with(".csv") {
            text = (layout.clean)(&text);
        }
        let parsed = layout.parse(&text, false).expect(name);
        assert_eq!(actual(&parsed), in_minor_units(expected), "{name}");
    }
}

fn actual(parsed: &Parsed) -> Value {
    let rows: Vec<Value> = parsed
        .rows
        .iter()
        .map(|row| json!([row.date, row.description, row.change, row.ref_no]))
        .collect();
    json!({
        "period": parsed.period.map(|period| period.to_string()),
        "start": parsed.span.from,
        "end": parsed.span.to,
        "opening": parsed.opening,
        "closing": parsed.closing,
        "rows": rows,
    })
}

/// The Node app wrote amounts as text, with a column for each direction.
fn in_minor_units(expected: &Value) -> Value {
    let amount = |text: &Value| -> Option<i64> {
        Some(text.as_str()?.replace('.', "").parse().expect("an amount"))
    };
    let mut expected = expected.clone();
    for row in expected["rows"].as_array_mut().expect("rows") {
        let (credited, debited) = (amount(&row[2]), amount(&row[3]));
        let change = credited.unwrap_or_default() - debited.unwrap_or_default();
        *row = json!([row[0], row[1], change, row[4]]);
    }
    for balance in ["opening", "closing"] {
        expected[balance] = json!(amount(&expected[balance]));
    }
    expected["period"] = covered(&expected["period"]);
    expected
}

/// The Node app named a month after the one its statement arrived in.
fn covered(period: &Value) -> Value {
    match period.as_str().map(str::parse) {
        Some(Ok(Period::Month(month))) => {
            json!(Period::Month(month.saturating_sub(1.month())).to_string())
        }
        _ => period.clone(),
    }
}
