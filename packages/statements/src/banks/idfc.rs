use jiff::civil::Date;
use networthdb_core::domains::ledger::services::CsvRow;

use crate::banks::lines::Direction;
use crate::banks::{Layout, Variant, lines};
use crate::text::amounts::{Numbers, amounts_in, parse_amount};
use crate::text::clean::clean;
use crate::text::dates::{Span, date_on_label_line, first_range, parse_date, range_after_label};
use crate::text::labels::label_pattern;
use crate::text::tables::{amount_after, table_column};
use crate::text::{filled_lines, pattern, window};

const NOTICES: [&str; 16] = [
    "Payment Modes",
    "PAYMENT MODES",
    "Pay via our new Mobile App",
    "Need help Check out our FAQs",
    "Need help? Check out our FAQs",
    "Pay Now        Pay in EMI",
    "3X rewards on UPI",
    "Refer this Credit Card",
    "CHECK OUT WHY",
    "Covert your IDFC FIRST Bank Credit Card",
    "Late payment fee would be levied if Minimum",
    "SPECIAL BENEFITS ON YOUR CARD",
    "OFFER OF THE MONTH",
    "YOU MADE A GREAT CHOICE",
    "Enjoy the Convenience",
    "Your Card Information",
];

pub const DEFAULT: Variant = Variant {
    bank: "idfc",
    name: "default",
    mail_subjects: &["Credit Card Statement"],
    mail_body: &[],
    layout: Some(Layout::new(
        |_| None,
        |_| Span::default(),
        |text| table_column(text, "STATEMENT SUMMARY", "Opening Balance", 2000),
        |text| amount_after(text, "Total Amount Due"),
        rows,
    )),
};

pub const WOW: Variant = Variant {
    bank: "idfc",
    name: "wow",
    mail_subjects: &[
        "FIRST WOW! Credit Card Statement",
        "FIRST WOW Credit Card Statement",
        "Your Credit Card Statement",
    ],
    mail_body: &[],
    layout: Some(Layout {
        clean: |raw| clean(raw, &["IMPORTANT INFORMATION"], &NOTICES),
        ..Layout::new(
            wow_date,
            |text| {
                range_after_label(text, "Statement Date", " to ")
                    .complete()
                    .or_else(|| first_range(window(text, 0, 500), " - "))
                    .or_else(|| range_after_label(text, "Statement Period", " - ").complete())
                    .unwrap_or_else(|| Span::until(wow_date(text)))
            },
            |text| {
                if is_stacked(text) {
                    stacked_opening(text)
                } else {
                    table_balances(text).map(|(opening, _)| opening)
                }
            },
            |text| {
                let stacked = is_stacked(text).then(|| stacked_closing(text)).flatten();
                stacked.or_else(|| table_balances(text).map(|(_, closing)| closing))
            },
            rows,
        )
    }),
};

fn wow_date(text: &str) -> Option<Date> {
    date_on_label_line(text, "Statement Date")
        .or_else(|| first_range(window(text, 0, 500), " - ")?.to)
}

/// Newer statements spread the sum of the balances over several lines.
fn is_stacked(text: &str) -> bool {
    let has = |label: &str| {
        text.to_ascii_lowercase()
            .contains(&label.to_ascii_lowercase())
    };
    has("Rewards Summary") || (has("EMI & Other Debits") && has("Payments & Refunds"))
}

/// The balances in the row of the summary table, where every amount has the rupee sign. This
/// table prints what the bank owes without a mark, so both count as below zero.
fn table_balances(text: &str) -> Option<(i64, i64)> {
    let start = label_pattern("STATEMENT SUMMARY").find(text)?.start();
    let mut has_header = false;
    for line in filled_lines(window(text, start, 2000)) {
        if pattern!(r"(?i)Bonus/Reward|Transaction Date").is_match(line) {
            return None;
        }
        let is_date = pattern!(
            r"(?i)^\d{1,2}/(?:\d{1,2}|[A-Z]{3})/\d{2,4}(?:\s+-\s+\d{1,2}/(?:\d{1,2}|[A-Z]{3})/\d{2,4})?$"
        );
        if is_date.is_match(line) {
            continue;
        }
        let amounts = amounts_in(line, Numbers::Any);
        let rupees = amounts
            .iter()
            .filter(|found| line[found.position..].trim_start().starts_with(['r', 'R']))
            .count();
        if rupees >= 4 && has_header {
            // The amount to pay at least comes first when the row has seven of them.
            let opening = amounts[usize::from(amounts.len() >= 7)].amount;
            return Some((-opening.abs(), -amounts.last()?.amount.abs()));
        }
        has_header |=
            amounts.len() < 3 && pattern!(r"(?i)Opening|Balance|Total|Previous").is_match(line);
    }
    None
}

/// The text before the transactions and the notices.
fn stacked_summary(text: &str) -> &str {
    pattern!(
        r"YOUR TRANSACTIONS|YOUR CARD INFORMATION|Your Card Information|Payment Modes|PAYMENT MODES|IMPORTANT INFORMATION"
    )
    .find(text)
    .map_or(text, |end| &text[..end.start()])
}

/// The amount with a `CR` or `DR` on the line of the label or above it.
fn stacked_opening(text: &str) -> Option<i64> {
    let summary = stacked_summary(text);
    label_pattern("Opening Balance")
        .find_iter(summary)
        .find_map(|label| {
            let start = summary[..label.start()]
                .rfind('\n')
                .map_or(0, |end| end + 1);
            let line = summary[start..].split('\n').next();
            let above = summary[..start].trim_end_matches('\n').rsplit('\n').next();
            line.and_then(marked_amount)
                .or_else(|| above.and_then(marked_amount))
        })
}

/// The amount after `=` below the label, else the last one near it. The last label counts.
fn stacked_closing(text: &str) -> Option<i64> {
    let summary = stacked_summary(text);
    label_pattern("Total Amount Due")
        .find_iter(summary)
        .filter_map(|label| {
            let below = window(summary, label.end(), 500);
            // `<= 2,000` is part of an offer.
            let is_offer = |line: &str| line.contains("<=") || line.contains(">=");
            let equation = below
                .split('\n')
                .filter(|line| line.contains('=') && !is_offer(line))
                .find_map(|line| rupee_amounts(line).next().map(|(amount, _)| amount).filter(|amount| *amount != 0));
            equation.or_else(|| {
                filled_lines(below)
                    .filter(|line| *line != "=" && !is_offer(line))
                    .take_while(|line| {
                        !pattern!(r"(?i)detailed breakdown|Pay Now|Rewards Available|Utilized|Minimum Amount Due")
                            .is_match(line)
                    })
                    .filter_map(|line| {
                        marked_amount(line)
                            .or_else(|| rupee_amounts(line).next().map(|(amount, _)| amount))
                            .filter(|amount| *amount != 0)
                    })
                    .last()
            })
        })
        .last()
}

/// Amounts with the rupee sign and decimals, and whether `CR` or `DR` follows.
fn rupee_amounts(line: &str) -> impl Iterator<Item = (i64, bool)> {
    pattern!(r"(?i)(?:r|Rs\.?|INR|₹)\s*([\d,]+\.\d{2})\s*(CR|DR)?")
        .captures_iter(line)
        .filter_map(|parts| {
            let mark = parts.get(2).map(|mark| mark.as_str());
            let amount = parse_amount(&format!("{} {}", &parts[1], mark.unwrap_or_default()))?;
            Some((amount, mark.is_some()))
        })
}

fn marked_amount(line: &str) -> Option<i64> {
    rupee_amounts(line)
        .find(|(amount, marked)| *marked && *amount != 0)
        .map(|(amount, _)| amount)
}

/// A transaction can go over several lines, from the one with its date to the one with its
/// amount.
fn rows(text: &str) -> Vec<CsvRow> {
    let Some(start) = pattern!(r"(?i)YOUR TRANSACTIONS").find(text) else {
        return Vec::new();
    };
    let section = &text[start.start()..];
    let end = pattern!(
        r"IMPORTANT INFORMATION|Refer this Credit Card|Refer a Credit Card|Enjoy the Convenience|SPECIAL BENEFITS ON YOUR CARD|OFFER OF THE MONTH|Payment Modes|PAYMENT MODES|PAY NOW|YOUR CARD INFORMATION|Your Card Information"
    );
    let section = end
        .find(section)
        .map_or(section, |end| &section[..end.start()]);

    let mut rows = Vec::new();
    let mut open = String::new();
    for line in filled_lines(section) {
        if pattern!(r"(?i)^(?:PAY NOW|PAYMENT MODES|AUTHORISED|REWARDS|Credit Limit|Refer a Credit Card|Refer this Credit Card|IMPORTANT INFORMATION)\b").is_match(line) {
            break;
        }
        if let Some(row) = transaction(line) {
            rows.extend(transaction(&std::mem::take(&mut open)));
            rows.push(row);
        } else if starts_with_date(line) {
            rows.extend(transaction(&std::mem::replace(&mut open, line.to_owned())));
        } else if !open.is_empty() {
            let is_amount = pattern!(r"(?i)^[\d,]+\.\d{2}\s*(?:DR|CR)$").is_match(line);
            let is_header = pattern!(
                r"(?i)^(?:Transaction|Date|Details|EMI|Eligibility|FX|Amount|Card Number|Purchases)"
            )
            .is_match(line);
            if is_amount || !is_header {
                open = format!("{open} {line}");
            }
            if is_amount {
                rows.extend(transaction(&std::mem::take(&mut open)));
            }
        }
    }
    rows.extend(transaction(&open));
    rows
}

fn date_prefix(line: &str) -> Option<regex::Captures<'_>> {
    pattern!(r"^(\d{1,2}/(?:\d{1,2}|[A-Za-z]{3})/\d{2,4}|\d{1,2}\s+[A-Za-z]{3}\s+\d{2})(?:\s+|$)")
        .captures(line)
}

fn starts_with_date(line: &str) -> bool {
    date_prefix(line).is_some_and(|date| parse_date(&date[1]).is_some())
}

fn transaction(line: &str) -> Option<CsvRow> {
    let date = date_prefix(line)?;
    let rest = line[date[0].len()..].trim();
    let mark = pattern!(r"(?i)\s+(DR|CR)$").captures(rest);
    let body = mark
        .as_ref()
        .map_or(rest, |mark| rest[..rest.len() - mark[0].len()].trim());
    let amount = pattern!(r"[\d,]+\.\d{2}").find_iter(body).last()?;
    // What a purchase abroad cost there.
    let description = pattern!(r"(?i)\s+USD\s+[\d,]+\.\d{2}$")
        .replace(body[..amount.start()].trim(), "")
        .into_owned();
    lines::row(
        parse_date(&date[1])?,
        &description,
        parse_amount(amount.as_str())?,
        Direction::from_mark(
            mark.as_ref()
                .map(|mark| mark.get(1).map_or("", |mark| mark.as_str())),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_a_transaction_over_several_lines() {
        let rows = rows(
            "YOUR TRANSACTIONS
Transaction Date Details Amount
01/May/2024 SHOP IN A
LONG STREET
1,340.00 DR
02 May 24 HOSTING USD 5.00 410.90
03/05/2024 PAYMENT
RECEIVED
20.00 CR
Rewards",
        );
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.date.day(), row.description.as_str(), row.change))
            .collect();
        assert_eq!(
            rows,
            [
                (1, "SHOP IN A LONG STREET", -134_000),
                (2, "HOSTING", -41_090),
                (3, "PAYMENT RECEIVED", 2000),
            ]
        );
    }
}
