//! Lines that several banks print alike.

use jiff::civil::Date;
use networthdb_core::domains::ledger::services::CsvRow;

use crate::text::amounts::parse_amount;
use crate::text::dates::parse_date;
use crate::text::pattern;

/// Which way the money of a line went.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Credit,
    Debit,
}

impl Direction {
    /// Reads `Cr` and `Dr`; most banks leave out the mark of a debit.
    pub fn from_mark(mark: Option<&str>) -> Self {
        match mark {
            Some(mark) if mark.starts_with(['C', 'c']) => Self::Credit,
            _ => Self::Debit,
        }
    }

    /// What an amount does to the balance, whatever its sign.
    pub fn change(self, amount: i64) -> i64 {
        match self {
            Self::Credit => amount.abs(),
            Self::Debit => -amount.abs(),
        }
    }
}

/// `amount` is without a sign. `None` when the line says nothing.
pub fn row(date: Date, description: &str, amount: i64, direction: Direction) -> Option<CsvRow> {
    let description = description.trim();
    (!description.is_empty()).then(|| CsvRow {
        date,
        description: description.to_owned(),
        ref_no: None,
        change: match direction {
            Direction::Credit => amount,
            Direction::Debit => -amount,
        },
    })
}

pub fn has_direction(line: &str) -> bool {
    pattern!(r"\b(?:DR|CR|Dr|Cr)\b").is_match(line)
}

/// A date, a description, the last number as the amount, and `DR` or `CR` after it.
pub fn dated_line(line: &str) -> Option<CsvRow> {
    let line = line.trim();
    let date = pattern!(
        r"^(\d{1,2}/\d{1,2}/\d{2,4}|\d{1,2}-\d{1,2}-\d{2,4}|\d{1,2}-[A-Za-z]{3}-\d{2,4}|\d{1,2}\s+[A-Za-z]{3}\s+\d{2,4})\s+"
    )
    .captures(line)?;
    let rest = line[date[0].len()..].trim();
    let mark = pattern!(r"\b(?:DR|CR|Dr|Cr)\b").find_iter(rest).last();
    let body = mark.map_or(rest, |mark| rest[..mark.start()].trim());
    let amount = pattern!(r"(?:Rs\.?\s*)?(?:[\d,]+(?:\.\d{1,2})?)")
        .find_iter(body)
        .last()?;
    // An amount below one rupee has no zero before its point.
    let cents = body[..amount.start()].ends_with('.') && !amount.as_str().contains('.');
    let (start, amount) = if cents {
        (amount.start() - 1, format!(".{}", amount.as_str()))
    } else {
        (amount.start(), amount.as_str().to_owned())
    };
    let description = pattern!(r"(?i)\s*Rs\.?\s*$").replace(body[..start].trim(), "");
    row(
        parse_date(&date[1])?,
        &description,
        parse_amount(&amount).unwrap_or_default(),
        Direction::from_mark(mark.map(|mark| mark.as_str())),
    )
}

/// The rows until the line with `end`, which is where the notices start.
pub fn rows_until(text: &str, end: &str, read: impl Fn(&str) -> Option<CsvRow>) -> Vec<CsvRow> {
    text.split('\n')
        .take_while(|line| !line.contains(end))
        .filter_map(read)
        .filter_map(without_currency)
        .collect()
}

fn without_currency(mut row: CsvRow) -> Option<CsvRow> {
    row.description = row.description.replace("Rs.", "").trim().to_owned();
    (!row.description.is_empty()).then_some(row)
}

/// The transactions of an Edge card: `24 Mar 21 11:18 am Shop Rs. 612.40 Dr`, on one line or with
/// the date on a line of its own.
pub fn edge_rows(text: &str) -> Vec<CsvRow> {
    let whole = pattern!(
        r"(?i)^(\d{1,2}\s+[A-Za-z]{3}\s+\d{2,4})(?:\s+\d{1,2}:(?:\d{2}(?::\d{2})?(?:\s*[AP]M)?)?)?\s+(.+?)\s+Rs\.?\s*([\d,]+(?:\.\d{1,2})?)\s*(Dr|Cr)?$"
    );
    let date_only = pattern!(r"^(\d{1,2}\s+[A-Za-z]{3}\s+\d{2,4})(?:\s+\d{1,2}:)?$");
    let time_only = pattern!(r"(?i)^(?:\d{1,2}:\d{2}(?:\s*[AP]M)?|\d{2}\s*[AP]M)$");
    let amount_only = pattern!(r"(?i)^(.+?)\s+Rs\.?\s*([\d,]+(?:\.\d{1,2})?)\s*(Dr|Cr)?$");

    let mut rows = Vec::new();
    let mut pending: Option<String> = None;
    for line in text
        .split('\n')
        .take_while(|line| !line.contains("End of Transactions"))
        .map(str::trim)
    {
        if let Some(parts) = whole.captures(line)
            && let Some(row) = edge_row(&parts[1], &parts[2], &parts[3], parts.get(4))
        {
            pending = None;
            rows.push(row);
        } else if line.is_empty() || time_only.is_match(line) {
        } else if let Some(date) = date_only.captures(line) {
            pending = Some(date[1].to_owned());
        } else if let Some(parts) = amount_only.captures(line)
            && let Some(date) = pending.take()
        {
            rows.extend(edge_row(&date, &parts[1], &parts[2], parts.get(3)));
        }
    }
    rows
}

fn edge_row(
    date: &str,
    description: &str,
    amount: &str,
    mark: Option<regex::Match<'_>>,
) -> Option<CsvRow> {
    let direction = match mark {
        Some(mark) => Direction::from_mark(Some(mark.as_str())),
        // Takes back a credit, so more is due.
        None if pattern!(r"(?i)\bexcess\s+credit\s+reversal\b").is_match(description) => {
            Direction::Debit
        }
        None if pattern!(r"(?i)\b(repayment|refund|reversal|payment received)\b")
            .is_match(description) =>
        {
            Direction::Credit
        }
        None => Direction::Debit,
    };
    let row = row(
        parse_date(date)?,
        description,
        parse_amount(amount).unwrap_or_default(),
        direction,
    )?;
    without_currency(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dated_lines() {
        for (line, description, change) in [
            ("01/05/2024 SHOP 12 34.50 DR", "SHOP 12", -3450),
            (
                "01-05-24 CARD PAYMENT Rs. 1,000.00 Cr",
                "CARD PAYMENT",
                100_000,
            ),
            ("01-MAY-2024 GST @ 18% .50", "GST @ 18%", -50),
            ("1 May 24 SHOP 10", "SHOP", -1000),
        ] {
            let row = dated_line(line).expect(line);
            assert_eq!(row.date.to_string(), "2024-05-01");
            assert_eq!(
                (row.description.as_str(), row.change),
                (description, change)
            );
        }
        for line in [
            "",
            "SHOP 10.00",
            "01/05/2024 10.00",
            "01/05/2024 SHOP",
            "45/05/2024 SHOP 1",
        ] {
            assert_eq!(dated_line(line), None, "{line}");
        }
    }

    #[test]
    fn reads_edge_rows_on_one_line_and_over_several() {
        let text = "24 Mar 21 11:18 am SHOP Rs. 612.40 Dr
25 Mar 21 04:
SHOP TWO Rs. 10
07 pm
26 Mar 21
Refund Rs. 5
27 Mar 21 Excess Credit Reversal Rs. 7
End of Transactions
28 Mar 21 SHOP Rs. 1 Dr";
        let rows: Vec<_> = edge_rows(text)
            .into_iter()
            .map(|row| (row.date.day(), row.description, row.change))
            .collect();
        assert_eq!(
            rows,
            [
                (24, "SHOP".to_owned(), -61_240),
                (25, "SHOP TWO".to_owned(), -1000),
                (26, "Refund".to_owned(), 500),
                (27, "Excess Credit Reversal".to_owned(), -700),
            ]
        );
    }
}
