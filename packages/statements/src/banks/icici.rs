use networthdb_core::domains::ledger::services::{CsvRow, csv_records};
use networthdb_core::domains::statements::period::Period;
use networthdb_core::shared::dates::DateRange;

use crate::banks::lines::Direction;
use crate::banks::{Layout, Parsed, Variant, lines};
use crate::error::FileError;
use crate::text::amounts::parse_amount;
use crate::text::clean::clean;
use crate::text::dates::{Span, date_after_label, parse_date, range_after_label};
use crate::text::pattern;
use crate::text::tables::{amount_below_line, table_column};

const CSV_ROWS: &str = "Transaction Details:";
const CSV_NOTICES: &str = "MESSAGE Details:";
/// A CSV file with fewer months is the export of one statement, whose month nothing says.
const YEAR_EXPORT_MONTHS: usize = 3;
const END: [&str; 1] = ["MOST IMPORTANT TERMS AND CONDITIONS (MITC)"];
const PERIOD_LABELS: [&str; 3] = [
    "Statement period :",
    "Statement Period:",
    "Statement Period",
];

const LAYOUT: Layout = Layout {
    clean: |raw| clean(raw, &END, &notices("SPENDS OVERVIEW")),
    export,
    ..Layout::new(
        |text| {
            date_after_label(text, "STATEMENT DATE").or_else(|| {
                PERIOD_LABELS
                    .into_iter()
                    .find_map(|label| range_after_label(text, label, " to ").to)
            })
        },
        |text| {
            PERIOD_LABELS
                .into_iter()
                .find_map(|label| range_after_label(text, label, " to ").complete())
                .unwrap_or_else(|| Span::until((LAYOUT.date)(text)))
        },
        |text| table_column(text, "Previous Balance", "Previous Balance", 300),
        |text| amount_below_line(summary(text), "Total Amount due"),
        text_rows,
    )
};

pub const DEFAULT: Variant = Variant {
    bank: "icici",
    name: "default",
    mail_subjects: &["ICICI Bank Credit Card Statement for the period"],
    mail_body: &[],
    layout: Some(LAYOUT),
};

pub const AMAZON: Variant = Variant {
    bank: "icici",
    name: "amazon",
    mail_subjects: &[
        "Amazon Pay ICICI Bank Credit Card Statement for the period",
        "ICICI Bank Credit Card Statement for the period",
    ],
    mail_body: &[],
    layout: Some(Layout {
        clean: |raw| {
            let text = clean(raw, &END, &notices("EARNINGS"));
            // The heading of the chart beside the transactions; the rest of its line stays.
            pattern!(r"(?i)SPENDS\s+OVERVIEW")
                .replace(&text, "")
                .into_owned()
        },
        ..LAYOUT
    }),
};

pub const CORAL: Variant = Variant {
    name: "coral",
    ..DEFAULT
};

pub const PLATINUM: Variant = Variant {
    name: "platinum",
    ..DEFAULT
};

fn notices(last: &str) -> [&str; 14] {
    [
        "For exclusive",
        "offers, visit",
        "IMPORTANT MESSAGES",
        "Download the iMobile Pay app",
        "CREDIT CARD STATEMENT",
        "GREAT    OFFERS    ON   YOUR   CARD",
        "IMPORTANT     INFORMATION      ON  YOUR   CREDIT   CARD",
        "ICICl Bank Rewards",
        "# International Spends",
        "Others-100%",
        "www.icicibank.com/offers",
        "For any query, you may write to us on customer.care",
        "T&C apply",
        last,
    ]
}

fn summary(text: &str) -> &str {
    let Some(start) = pattern!(r"(?i)STATEMENT\s+SUMMARY").find(text) else {
        return text;
    };
    let summary = &text[start.start()..];
    pattern!(r"(?i)SPENDS\s+OVERVIEW|Interest will be charged if your|Minimum Amount due")
        .find(summary)
        .map_or(summary, |end| &summary[..end.start()])
}

/// The export of the bank's website, with the transactions between two headings.
fn export(text: &str, annual: bool) -> Result<Option<Parsed>, FileError> {
    if !text.contains(CSV_ROWS) {
        return Ok(None);
    }
    let records = csv_records(text).map_err(FileError::Csv)?;
    let starts_with = |record: &Vec<String>, heading| {
        record
            .first()
            .is_some_and(|field| field.trim().starts_with(heading))
    };
    let rows: Vec<_> = records
        .iter()
        .skip_while(|record| !starts_with(record, CSV_ROWS))
        .take_while(|record| !starts_with(record, CSV_NOTICES))
        .skip_while(|record| {
            !record
                .first()
                .is_some_and(|field| field.trim().eq_ignore_ascii_case("date"))
        })
        .filter_map(|record| csv_row(record))
        .collect();
    let mut days: Vec<_> = rows.iter().map(|row| row.date).collect();
    days.sort_unstable();
    let period = days
        .first()
        .copied()
        .zip(days.last().copied())
        .and_then(|(from, to)| {
            days.dedup_by_key(|day| day.first_of_month());
            (annual || days.len() >= YEAR_EXPORT_MONTHS)
                .then(|| Period::fiscal_year_of(DateRange { from, to }))
        });
    Ok(Some(Parsed {
        period,
        rows,
        ..Parsed::default()
    }))
}

fn csv_row(record: &[String]) -> Option<CsvRow> {
    let field = |index: usize| record.get(index).map_or("", |field| field.trim());
    let amount = match field(6) {
        "" => field(5),
        amount => amount,
    };
    // Exports of a year number their rows; a short number is not a reference.
    let is_row_number =
        |text: &str| text.len() <= 3 && text.bytes().all(|byte| byte.is_ascii_digit());
    Some(CsvRow {
        date: parse_date(field(0))?,
        description: field(2).to_owned(),
        ref_no: Some(field(1).to_owned()).filter(|reference| !is_row_number(reference)),
        // The amounts are what the card's owner owes.
        change: -parse_amount(amount)?,
    })
}

fn text_rows(text: &str) -> Vec<CsvRow> {
    joined_lines(text)
        .iter()
        .filter_map(|line| {
            let parts = transaction(line)?;
            let description = pattern!(r"\s+-?\d+$").replace(parts[3].trim(), "");
            let mut row = lines::row(
                parse_date(&parts[1])?,
                &description,
                parse_amount(&parts[4])?,
                Direction::from_mark(parts.get(5).map(|mark| mark.as_str())),
            )?;
            row.ref_no = Some(parts[2].to_owned());
            Some(row)
        })
        .collect()
}

fn transaction(line: &str) -> Option<regex::Captures<'_>> {
    pattern!(r"(?i)^(\d{1,2}/\d{1,2}/\d{4})\s+(\d+)\s+(.+?)\s+([\d,]+\.\d{2})\s*(CR|DR)?$")
        .captures(line)
}

/// Starts each line at its date, since the chart beside the transactions leaves words in front,
/// and puts an amount and the end of a description that wrapped back on the line of the date.
fn joined_lines(text: &str) -> Vec<String> {
    let date = pattern!(r"\d{1,2}/\d{1,2}/\d{4}");
    let mut lines = text
        .split('\n')
        .map(|line| {
            date.find(line)
                .map_or(line, |date| &line[date.start()..])
                .trim()
        })
        .filter(|line| !line.is_empty())
        .peekable();
    let mut joined = Vec::new();
    while let Some(line) = lines.next() {
        let wraps = date.is_match(line) && transaction(line).is_none();
        let points_and_amount =
            |next: &&str| pattern!(r"(?i)^-?\d+\s+[\d,]+\.\d{2}\s*(?:CR|DR)?$").is_match(next);
        match lines.next_if(|next| wraps && points_and_amount(next)) {
            Some(amount) => {
                let tail = lines.next_if(|next| pattern!(r"^[A-Z][A-Z .]{0,24}$").is_match(next));
                let tail = tail.map(|tail| format!(" {tail}")).unwrap_or_default();
                joined.push(format!("{line}{tail} {amount}"));
            }
            None => joined.push(line.to_owned()),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_a_transaction_over_three_lines() {
        let rows =
            text_rows("Travel-40% 01/05/2024 123456 SHOP IN A\n12 1,340.00 CR\nLONG STREET\nTotal");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].description, "SHOP IN A LONG STREET");
        assert_eq!(rows[0].change, 134_000);
        assert_eq!(rows[0].ref_no.as_deref(), Some("123456"));
    }
}
