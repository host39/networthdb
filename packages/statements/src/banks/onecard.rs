use std::collections::VecDeque;

use jiff::ToSpan;
use jiff::civil::Date;
use networthdb_core::domains::ledger::services::CsvRow;

use crate::banks::lines::Direction;
use crate::banks::{Layout, Variant, lines};
use crate::text::amounts::parse_amount;
use crate::text::clean::clean;
use crate::text::dates::{Span, date_after_label, first_range, parse_date};
use crate::text::{pattern, window};

const NOTICES: &str = "IMPORTANT INFORMATION";

pub const DEFAULT: Variant = Variant {
    bank: "onecard",
    name: "default",
    mail_subjects: &["OneCard Statement", "One Credit Card Statement"],
    mail_body: &[],
    layout: Some(Layout {
        clean: |raw| clean(raw, &[NOTICES], &[]),
        ..Layout::new(
            |text| date_after_label(text, "Statement Date"),
            |text| {
                title_span(text)
                    .or_else(|| first_range(window(text, 0, 2000), " - "))
                    .unwrap_or_else(|| Span::until(date_after_label(text, "Statement Date")))
            },
            opening,
            closing,
            rows,
        )
    }),
};

fn title_span(text: &str) -> Option<Span> {
    let days = pattern!(
        r"(?i)One(?:Card| Credit Card) Statement\s*\((\d{1,2}\s+[A-Z]{3}\s+\d{4})\s*-\s*(\d{1,2}\s+[A-Z]{3}\s+\d{4})\s*\)"
    )
    .captures(window(text, 0, 2000))?;
    Span {
        from: parse_date(&days[1]),
        to: parse_date(&days[2]),
    }
    .complete()
}

fn summary(text: &str) -> &str {
    pattern!(r"(?i)TRANSACTION HISTORY|IMPORTANT INFORMATION|Sample Illustration of Interest")
        .find(text)
        .map_or(text, |end| &text[..end.start()])
}

fn amount_alone(line: &str) -> Option<i64> {
    pattern!(r"^-?[\d,]+\.\d{2}$")
        .is_match(line.trim())
        .then(|| parse_amount(line))?
}

fn is_summary_label(line: &str) -> bool {
    pattern!(
        r"(?i)^(?:Spends|Interest|Fees|Repayments|New EMI|Paid via|Total Amount|Minimum|If the Total|TRANSACTION)"
    )
    .is_match(line)
}

/// The amount beside the label, on the line above it or on the one below.
fn opening(text: &str) -> Option<i64> {
    let summary = summary(text);
    let label = pattern!(
        r"(?i)Opening Balance\s*\(as on\s+\d{1,2}\s+[A-Z]{3}\s+\d{4}\)(?:\s*(-?[\d,]+\.\d{2}))?"
    )
    .captures(summary)?;
    if let Some(amount) = label.get(1) {
        return parse_amount(amount.as_str());
    }
    let label = label.get(0)?;
    let above = summary[..label.start()]
        .rsplit('\n')
        .skip(1)
        .take(3)
        .map(str::trim)
        .find(|line| !line.is_empty());
    let below = summary[label.end()..]
        .split('\n')
        .take(6)
        .map(str::trim)
        .find(|line| !line.is_empty());
    above
        .and_then(amount_alone)
        .or_else(|| below.and_then(amount_alone))
}

/// The last amount after `Total Amount Due`: a quiet month prints it more than once.
fn closing(text: &str) -> Option<i64> {
    let lines: Vec<&str> = summary(text).split('\n').collect();
    lines
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, line)| total_due(line, &lines[index + 1..]))
}

fn total_due(line: &str, below: &[&str]) -> Option<i64> {
    let rest = &pattern!(r"(?i)Total Amount Due\b(.*)$").captures(line)?[1];
    let by_points = |line: &str| pattern!(r"(?i)Paid via points").is_match(line);
    let beside = || pattern!(r"(-?[\d,]+\.\d{2})\s*$").captures(rest);
    if !by_points(line)
        && let Some(amount) = beside()
    {
        return parse_amount(&amount[1]);
    }
    below
        .iter()
        .take(8)
        .map(|line| line.trim())
        .filter(|line| !by_points(line))
        .take_while(|line| !is_summary_label(line))
        .find_map(amount_alone)
}

/// The amounts of a transaction can be on its line, on the next one, or in a block above all of
/// them.
fn rows(text: &str) -> Vec<CsvRow> {
    let Some(end) = title_span(text).and_then(|span| span.to) else {
        return Vec::new();
    };
    let history = pattern!(r"(?i)TRANSACTION HISTORY[^\n]*\n")
        .find(text)
        .map_or(text, |heading| &text[heading.end()..]);
    let history = history
        .find(NOTICES)
        .map_or(history, |notices| &history[..notices]);
    let mut rows = Vec::new();
    let mut block = VecDeque::new();
    let mut lines = history.split('\n').map(str::trim).peekable();
    while let Some(line) = lines.next() {
        if let Some(amount) = amount_alone(line) {
            let mut amounts = VecDeque::from([amount]);
            while let Some(amount) = lines.peek().and_then(|line| amount_alone(line)) {
                amounts.push_back(amount);
                lines.next();
            }
            let next = lines.clone().find(|line| !line.is_empty());
            if next.is_some_and(takes_block) {
                block.append(&mut amounts);
            }
            continue;
        }
        if let Some(parts) = amount_first(line) {
            let (amount, day, description) = parts;
            rows.extend(transaction(day, description, amount, end));
            continue;
        }
        let Some(parts) = pattern!(r"^(\d{1,2}\s+[A-Za-z]{3})\s+(.+)$").captures(line) else {
            continue;
        };
        let (_, [day, rest]) = parts.extract();
        let (description, amounts) = trailing_amounts(rest);
        let below = || {
            let mut ahead = lines.clone().filter(|line| !line.is_empty());
            ahead.next().and_then(amount_alone)
        };
        // One number on the line is its reward points when the amount stands elsewhere.
        let amount = if amounts.len() >= 2 {
            amounts.last().copied()
        } else if let Some(amount) = below() {
            lines.by_ref().find(|line| !line.is_empty());
            Some(amount)
        } else {
            block.pop_front().or(amounts.first().copied())
        };
        rows.extend(amount.and_then(|amount| transaction(day, description, amount, end)));
    }
    rows
}

/// `Amount (Rs.)` or a transaction without an amount before it follows a block of amounts.
fn takes_block(line: &str) -> bool {
    pattern!(r"(?i)^Amount\s*\(Rs\.\)").is_match(line)
        || pattern!(r"^\d{1,2}\s+[A-Za-z]{3}\s+.").is_match(line)
}

fn amount_first(line: &str) -> Option<(i64, &str, &str)> {
    let parts = pattern!(r"^([\d,]+\.\d{2})\s+(\d{1,2}\s+[A-Za-z]{3})\s+(.+)$").captures(line)?;
    let (_, [amount, day, description]) = parts.extract();
    Some((parse_amount(amount)?, day, trailing_amounts(description).0))
}

/// The text without the amounts at its end, and those amounts.
fn trailing_amounts(line: &str) -> (&str, Vec<i64>) {
    let Some(tail) = pattern!(r"(?:\s+-?[\d,]+\.\d{2})+$").find(line) else {
        return (line, Vec::new());
    };
    let amounts = tail
        .as_str()
        .split_whitespace()
        .filter_map(parse_amount)
        .collect();
    (line[..tail.start()].trim(), amounts)
}

/// The line has no year: it is the one of the statement, or the year before for a December line
/// in January.
fn transaction(day: &str, description: &str, amount: i64, end: Date) -> Option<CsvRow> {
    if pattern!(r"^\d{4}$").is_match(description) {
        return None;
    }
    let in_year = |year: i16| parse_date(&format!("{day} {year}"));
    let date = match in_year(end.year()) {
        Some(date) if date > end.saturating_add(21.days()) => in_year(end.year() - 1)?,
        date => date?,
    };
    let is_credit = amount < 0
        || pattern!(r"(?i)\b(?:repayments?|refunds?|paid\s+(?:with|via)(?:\s+\w+)*\s+points?)\b")
            .is_match(description);
    let direction = if is_credit {
        Direction::Credit
    } else {
        Direction::Debit
    };
    lines::row(date, description, amount.abs(), direction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_amounts_beside_below_and_above() {
        let text = "OneCard Statement (17 Dec 2022 - 16 Jan 2023)
TRANSACTION HISTORY
18 Dec Shop ECOM 4.65 232.50
19 Dec Diner ECOM 8.23
411.50
70.00 20 Dec Market
12.00
5.00
Amount (Rs.)
2 Jan Paid Via Debit Card Repayments
3 Jan Cinema
IMPORTANT INFORMATION
4 Jan Notice 1.00 1.00";
        let rows: Vec<_> = rows(text)
            .into_iter()
            .map(|row| (row.date.to_string(), row.description, row.change))
            .collect();
        let expected = [
            ("2022-12-18", "Shop ECOM", -23_250),
            ("2022-12-19", "Diner ECOM", -41_150),
            ("2022-12-20", "Market", -7000),
            ("2023-01-02", "Paid Via Debit Card Repayments", 1200),
            ("2023-01-03", "Cinema", -500),
        ];
        assert_eq!(
            rows,
            expected.map(|(date, text, change)| (date.to_owned(), text.to_owned(), change))
        );
    }
}
