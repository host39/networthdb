use networthdb_core::domains::ledger::services::CsvRow;

use crate::banks::lines::Direction;
use crate::banks::{Layout, Variant, lines};
use crate::text::amounts::{first_amount, parse_amount};
use crate::text::clean::{clean, trim};
use crate::text::dates::{Span, date_after_label, parse_date, range_near};
use crate::text::labels::label_pattern;
use crate::text::pattern;
use crate::text::tables::{amount_after, table_column};

const INVOICE: &str = "Invoice No :";
const END: [&str; 1] = ["********** End of Statement **********"];
const NOTICES: [&str; 9] = [
    "*TAD for the month consists of current month purchases",
    "Presenting Rupay Platinum",
    "PNB GENIE",
    "Scan and download",
    "Always get MORE",
    "Reward points details",
    "Why pay in Rupees",
    "CAUTION :",
    "Please make all Cheque",
];

const LAYOUT: Layout = Layout {
    clean: |raw| clean(&without_advertisements(raw), &END, &NOTICES),
    ..Layout::new(
        |text| {
            date_after_label(text, "Invoice Date :")
                .or_else(|| range_near(text, "From", " to ")?.to)
        },
        |text| range_near(text, "From", " to ").unwrap_or_else(|| Span::until((LAYOUT.date)(text))),
        |text| table_column(text, "Account Summary", "Previous Balance", 2000),
        |text| {
            table_column(text, "Account Summary", "Total Amount Due for Month", 2000)
                .or_else(|| stacked_amount(text, "Total Amount Due for Month"))
                .or_else(|| stacked_amount(text, "Total Amount Due"))
                .or_else(|| amount_after(text, "Total Amount Due for Month"))
                .or_else(|| amount_after(text, "Total Amount Due :"))
        },
        |text| text.split('\n').filter_map(line).collect(),
    )
};

pub const DEFAULT: Variant = Variant {
    bank: "pnb",
    name: "default",
    mail_subjects: &["Your PNB Credit Card Statement for the month"],
    mail_body: &[],
    layout: Some(LAYOUT),
};

pub const PLATINUM: Variant = Variant {
    bank: "pnb",
    name: "platinum",
    mail_subjects: &[
        "Your PNB RUPAY PLATINUM Credit Card Statement for the month",
        "Your PNB Credit Card Statement for the month",
    ],
    mail_body: &[],
    layout: Some(LAYOUT),
};

/// Newer statements start with advertisements.
fn without_advertisements(raw: &str) -> String {
    let advertisements = ["Presenting Rupay Platinum", "Scan below QR", "PNB GENIE"];
    let advertised = raw.find(INVOICE).is_some_and(|invoice| {
        invoice >= 4000
            || advertisements
                .iter()
                .any(|marker| raw[..invoice].contains(marker))
    });
    trim(raw, if advertised { INVOICE } else { "" }, &END)
}

/// Some files list all labels first and their values after them, in the same order.
fn stacked_amount(text: &str, label: &'static str) -> Option<i64> {
    let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
    let start = lines.iter().position(|line| line.contains(INVOICE))?;
    let labels = 1 + lines[start + 1..]
        .iter()
        .take_while(|line| line.ends_with(':'))
        .count();
    let values = start + labels;
    let first_value = lines[values..].iter().position(|line| {
        pattern!(r"\d{4}CC\d+|\d+X+\d+|^-?\d[\d,]*(?:\.\d+)?$").is_match(line)
            || parse_date(line).is_some()
    })?;
    let index = lines[start..values]
        .iter()
        .position(|line| label_pattern(label).is_match(line))?;
    first_amount(lines.get(values + first_value + index)?)
}

/// The day of the transaction, the day it was posted, the description and the amount.
fn line(line: &str) -> Option<CsvRow> {
    let parts = pattern!(
        r"(?i)^(\d{1,2}-[A-Z]{3}-\d{4})\s+\d{1,2}-[A-Z]{3}-\d{4}\s+(.*?)([\d,]+\.\d{2})\s*(Cr|Dr)?$"
    )
    .captures(line.trim())?;
    lines::row(
        parse_date(&parts[1])?,
        &parts[2],
        parse_amount(&parts[3])?,
        Direction::from_mark(parts.get(4).map(|mark| mark.as_str())),
    )
}
