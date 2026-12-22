//! Balances from the summary of a statement, a table that extraction flattens to lines.

use crate::text::amounts::{Numbers, amounts_in, first_amount, parse_amount};
use crate::text::labels::{after_label, label_pattern};
use crate::text::{filled_lines, pattern, window};

/// The balances of a summary table: the first and the last column.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Column {
    Opening,
    Closing,
}

fn is_date_line(line: &str) -> bool {
    pattern!(r"(?i)^\d{1,2}/(?:\d{1,2}|[A-Za-z]{3})/\d{2,4}$").is_match(line)
}

/// The amount under `column` in the table that starts at `context`.
pub fn table_column(
    text: &str,
    context: &'static str,
    column: &'static str,
    length: usize,
) -> Option<i64> {
    let start = label_pattern(context).find(text)?.start();
    let mut headers: Vec<&str> = Vec::new();
    for line in window(text, start, length).split('\n') {
        let stripped = line.trim();
        if pattern!(r"(?i)Bonus/Reward|Transaction Date|Transaction Details|Reward Summary")
            .is_match(line)
        {
            return None;
        }
        if stripped.is_empty() || is_date_line(stripped) {
            continue;
        }
        let amounts = amounts_in(line, Numbers::Any);
        let has_header = || {
            headers.iter().any(|line| {
                pattern!(r"(?i)Opening|Balance|Total\s+Dues|Credits|Debits|Charges|Payment|Purchase|Finance")
                    .is_match(line)
            })
        };
        if amounts.len() >= 3 && has_header() {
            let position = header_position(&headers, column)?;
            return amounts
                .iter()
                .min_by_key(|found| found.position.abs_diff(position))
                .map(|found| found.amount);
        }
        headers.push(line);
    }
    None
}

/// Where the header of a column starts. A header over two lines counts by its last word.
fn header_position(headers: &[&str], column: &'static str) -> Option<usize> {
    let position = |line: &&str, label| label_pattern(label).find(line).map(|found| found.start());
    if let Some(exact) = headers.iter().find_map(|line| position(line, column)) {
        return Some(exact);
    }
    let last = column.split_whitespace().next_back()?;
    let first = column.split_whitespace().next()?;
    headers
        .iter()
        .rev()
        .find_map(|line| position(line, last))
        .or_else(|| headers.iter().find_map(|line| position(line, first)))
}

/// The balance in the row number `row` with at least three decimal amounts after the label.
pub fn table_row(text: &str, after: &'static str, row: usize, column: Column) -> Option<i64> {
    let amounts = after_label(text, after, 1200)?
        .split('\n')
        .map(|line| amounts_in(line, Numbers::Decimal))
        .filter(|amounts| amounts.len() >= 3)
        .nth(row - 1)?;
    match column {
        Column::Opening => amounts.first(),
        Column::Closing => amounts.last(),
    }
    .map(|found| found.amount)
}

/// The amount below a line that is the label and nothing else.
pub fn amount_below_line(text: &str, label: &str) -> Option<i64> {
    let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.eq_ignore_ascii_case(label))
        .find_map(|(index, _)| {
            lines[index + 1..]
                .iter()
                .take(7)
                .filter(|line| !line.is_empty() && !is_date_line(line))
                .find_map(|line| first_amount(line))
        })
}

/// The first amount after the label, on its line or below.
pub fn amount_after(text: &str, label: &'static str) -> Option<i64> {
    filled_lines(after_label(text, label, 400)?)
        .filter(|line| !is_date_line(line))
        .find_map(first_amount)
}

/// The first amount on the lines below the label, one with decimals before one without.
pub fn amount_on_next_line(text: &str, label: &'static str) -> Option<i64> {
    let (_, below) = after_label(text, label, 400)?.split_once('\n')?;
    filled_lines(below).find_map(|line| {
        amounts_in(line, Numbers::Decimal)
            .first()
            .or(amounts_in(line, Numbers::Any).first())
            .map(|found| found.amount)
    })
}

/// The summary of an Edge card: eight amounts whose labels the file draws as pictures.
pub mod edge {
    use super::{parse_amount, pattern, window};

    const LABELS: [&str; 8] = [
        "Opening Balance",
        "Spends",
        "Cash Advances",
        "Fees & Charges",
        "Interest Charges",
        "Repayments & Refunds",
        "Paid via points",
        "Total Amount Due",
    ];

    /// Writes the labels in front of their amounts, unless the text has them.
    pub fn add_labels(text: &str) -> String {
        if text.contains(LABELS[0]) && text.contains(LABELS[7]) {
            return text.to_owned();
        }
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let dated = pattern!(
            r"^\s*(?:\d{1,2}/\d{1,2}/\d{4}|\d{1,2}\s+[A-Za-z]{3}\s+\d{4})\s+Rs\.?\s*-?\d[\d,]*(?:\.\d+)?\s*$"
        );
        let amount = pattern!(
            r"^(\s*)((?:\d{1,2}/\d{1,2}/\d{4}|\d{1,2}\s+[A-Za-z]{3}\s+\d{4})\s+)?(Rs\.?\s*-?\d[\d,]*(?:\.\d+)?)\s*$"
        );
        let Some(start) = lines.iter().position(|line| dated.is_match(line)) else {
            return text.to_owned();
        };
        let rows: Vec<usize> = (start..lines.len())
            .filter(|index| !lines[*index].trim().is_empty())
            .take_while(|index| amount.is_match(&lines[*index]))
            .take(LABELS.len())
            .collect();
        if rows.len() < LABELS.len() {
            return text.to_owned();
        }
        for (row, label) in rows.into_iter().zip(LABELS) {
            let line = &lines[row];
            let labelled = amount.captures(line).map(|parts| {
                let indent = &parts[1];
                let amount = &line[parts.get(3).map_or(0, |amount| amount.start())..];
                match parts.get(2) {
                    Some(date) => format!("{indent}{label}  {}  {amount}", date.as_str().trim()),
                    None => format!("{indent}{label}  {amount}"),
                }
            });
            if let Some(labelled) = labelled {
                lines[row] = labelled;
            }
        }
        lines.join("\n")
    }

    /// The amount next to the date that the opening balance is from.
    pub fn opening(text: &str) -> Option<i64> {
        let date = pattern!(r"(?i)\d{1,2}/\d{1,2}/\d{4}|\d{1,2}\s+[A-Z]{3}\s+\d{4}");
        window(text, 0, 4000).split('\n').find_map(|line| {
            let date = date.find(line)?;
            let amount = rupees(line)?;
            (amount.start() >= date.start()).then(|| parse_amount(amount.as_str()))?
        })
    }

    /// What is due stands first on the page.
    pub fn closing(text: &str) -> Option<i64> {
        parse_amount(rupees(window(text, 0, 3000))?.as_str())
    }

    fn rupees(text: &str) -> Option<regex::Match<'_>> {
        pattern!(r"(?i)Rs\.?\s*(?:-?\d[\d,]*(?:\.\d+)?|\.\d+)").find(text)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn labels_a_summary_without_words() {
            let amounts = [
                "01/05/2024 Rs. 0.00",
                "Rs. 10.00",
                "",
                "Rs. 0.00",
                "Rs. 0.00",
            ];
            let rest = ["Rs. 0.00", "Rs. 0.00", "Rs. 0.00", "  Rs. 10.00"];
            let text = [&amounts[..], &rest[..]].concat().join("\n");
            let labelled = add_labels(&text);
            assert!(
                labelled.starts_with("Opening Balance  01/05/2024  Rs. 0.00\nSpends  Rs. 10.00\n")
            );
            assert!(labelled.ends_with("\n  Total Amount Due  Rs. 10.00"));
            assert_eq!(add_labels(&labelled), labelled);
            assert_eq!(add_labels("01/05/2024 Rs. 0.00"), "01/05/2024 Rs. 0.00");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMARY: &str = "Account Summary
Opening      Payment/   New Purchases/  Closing
Balance      Credits    Debits          Balance
01/05/2024
 100.00       20.00      50.00           130.00
Reward Summary";

    #[test]
    fn reads_columns_and_rows() {
        let column = |name| table_column(SUMMARY, "Account Summary", name, 2000);
        assert_eq!(column("Opening Balance"), Some(10_000));
        assert_eq!(column("Payment"), Some(2000));
        assert_eq!(
            table_column(SUMMARY, "Reward Summary", "Opening", 2000),
            None
        );
        for (which, amount) in [(Column::Opening, 10_000), (Column::Closing, 13_000)] {
            assert_eq!(
                table_row(SUMMARY, "Account Summary", 1, which),
                Some(amount)
            );
        }
        assert_eq!(
            table_row(SUMMARY, "Account Summary", 2, Column::Opening),
            None
        );
    }

    #[test]
    fn reads_amounts_by_their_label() {
        let text = "Total Amount Due\n01/05/2024\nRs. 12.50 Dr\nMinimum Due 3.00";
        assert_eq!(amount_below_line(text, "total amount due"), Some(1250));
        assert_eq!(amount_after(text, "Total Amount Due"), Some(1250));
        assert_eq!(amount_after(text, "Minimum Due"), Some(300));
        assert_eq!(amount_on_next_line(text, "Total Amount Due"), Some(100));
        assert_eq!(amount_on_next_line(text, "Minimum Due"), None);
    }
}
