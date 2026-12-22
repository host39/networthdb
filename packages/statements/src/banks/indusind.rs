use networthdb_core::domains::ledger::services::CsvRow;

use crate::banks::{Layout, Variant, lines};
use crate::text::amounts::{Numbers, amounts_in, parse_amount};
use crate::text::clean::clean;
use crate::text::dates::{Span, date_after_label, range_near};
use crate::text::labels::label_pattern;
use crate::text::tables::{amount_below_line, amount_on_next_line};
use crate::text::{filled_lines, pattern, window};

const NOTICES: [&str; 15] = [
    "IMPORTANT MESSAGES:",
    "IMPORTANTMESSAGES:",
    "PROMOTIONAL MESSAGES:",
    "PROMOTIONALMESSAGES:",
    "MARKETING MESSAGE",
    "MARKETINGMESSAGE",
    "NOTE: *Total of points redeemed",
    "With IndusAlerts",
    "Secure your IndusInd Bank Credit Card on-the-go",
    "HOW TO MAKE PAYMENTS",
    "FEES & CHARGES",
    "CREDIT AND CASH WITHDRAWAL LIMITS",
    "Pleasedrawyourcheque",
    "Closest IndusInd Bank ATM Drop Box",
    "Manage your Card with instant Card blocking",
];

const LAYOUT: Layout = Layout {
    clean: |raw| {
        clean(
            raw,
            &["Rewards Opening Balance", "Rewards OpeningBalance"],
            &NOTICES,
        )
    },
    ..Layout::new(
        |text| {
            span(text)
                .to
                .or_else(|| date_after_label(text, "Statement Date"))
        },
        span,
        |text| amount_below_line(summary(text), "Previous Balance"),
        |text| total_outstanding(text).or_else(|| amount_on_next_line(text, "Total Amount Due")),
        rows,
    )
};

pub const DEFAULT: Variant = Variant {
    bank: "indusind",
    name: "default",
    mail_subjects: &["IndusInd Bank Credit Card"],
    mail_body: &[],
    layout: Some(LAYOUT),
};

pub const AMEX_EPAY: Variant = Variant {
    name: "amex-epay",
    ..DEFAULT
};

pub const AURAEDGE: Variant = Variant {
    name: "auraedge",
    ..DEFAULT
};

fn span(text: &str) -> Span {
    range_near(text, "Statement Period", " To ").unwrap_or_default()
}

/// The box above the transactions.
fn summary(text: &str) -> &str {
    pattern!(
        r"(?i)ACCOUNTSUMMARY|Account\s*SUMMARY|Statement Period|Purchases\s*&\s*Cash Transactions"
    )
    .find(text)
    .map_or_else(|| window(text, 0, 2500), |end| &text[..end.start()])
}

/// What is due including loans, under the heading `Total Outstanding` beside the transactions.
fn total_outstanding(text: &str) -> Option<i64> {
    let start = label_pattern("Total Outstanding")
        .find(window(text, 0, 12_000))?
        .start();
    let area = window(text, start, 700);
    let area = pattern!(r"(?i)\n\s*Rewards\b")
        .find(area)
        .map_or(area, |end| &area[..end.start()]);
    if let Some(debit) = pattern!(r"(?i)([\d,]+\.\d{2})\s*DR\b")
        .captures_iter(area)
        .last()
    {
        return parse_amount(&debit[1]);
    }
    let (_, below) = area.split_once('\n')?;
    let mut alone = None;
    let mut total = None;
    for line in filled_lines(below) {
        if pattern!(r"(?i)^(?:Rewards\b|Invoice\b|Payment\s*Due\s*Date\b)").is_match(line) {
            break;
        }
        let amounts = amounts_in(line, Numbers::Decimal);
        match amounts.as_slice() {
            [] => {}
            [only] => alone = Some(only.amount),
            [.., last] if pattern!(r"(?i)^Total\b").is_match(line) => total = Some(last.amount),
            _ => {}
        }
    }
    alone.or(total)
}

fn rows(text: &str) -> Vec<CsvRow> {
    joined_lines(text)
        .iter()
        .filter(|line| !line.to_ascii_uppercase().starts_with("TOTAL") && !line.contains(" To "))
        .filter(|line| lines::has_direction(line))
        .filter_map(|line| lines::dated_line(until_first_direction(line)))
        .filter_map(|mut row| {
            row.description = pattern!(r"\s+\d{1,7}$")
                .replace(&row.description, "")
                .trim()
                .to_owned();
            (!row.description.is_empty()).then_some(row)
        })
        .collect()
}

/// Puts the amount of a transaction that wrapped back on the line of its date.
fn joined_lines(text: &str) -> Vec<String> {
    let is_dated = |line: &str| pattern!(r"^\d{1,2}/\d{1,2}/\d{4}\b").is_match(line);
    let mut joined = Vec::new();
    let mut lines = text.split('\n').map(str::trim).peekable();
    while let Some(line) = lines.next() {
        let wraps = is_dated(line) && !lines::has_direction(line);
        match lines.next_if(|next| wraps && lines::has_direction(next) && !is_dated(next)) {
            Some(rest) => joined.push(format!("{line} {rest}")),
            None => joined.push(line.to_owned()),
        }
    }
    joined
}

/// Leaves out the total that stands beside the transactions.
fn until_first_direction(line: &str) -> &str {
    pattern!(r"\b(?:DR|CR|Dr|Cr)\b")
        .find(line)
        .map_or(line, |mark| &line[..mark.end()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_wrapped_lines_and_leaves_out_the_total() {
        let rows = rows(
            "01/05/2024 SHOP RETAIL 12\n340.00 DR\n02/05/2024 FEE 0 3.00 DR 549.50 CR\nTotal 343.00 DR",
        );
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.description.as_str(), row.change))
            .collect();
        assert_eq!(rows, [("SHOP RETAIL", -34_000), ("FEE", -300)]);
    }
}
