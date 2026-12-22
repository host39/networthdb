use jiff::civil::Date;
use networthdb_core::domains::ledger::services::CsvRow;

use crate::banks::lines::Direction;
use crate::banks::{Layout, Variant, lines};
use crate::text::amounts::parse_amount;
use crate::text::clean::clean;
use crate::text::dates::{Span, date_on_label_line, first_range, parse_date, range_after_label};
use crate::text::tables::{Column, amount_on_next_line, edge, table_row};
use crate::text::{pattern, window};

const END: &str = "End of Transactions";

/// Cards of the Edge app print the same statement for every bank behind them.
pub const EDGE_FAMILY: Layout = Layout::new(
    |text| edge_span(text).to,
    edge_span,
    edge::opening,
    edge::closing,
    |text| lines::rows_until(text, END, lines::dated_line),
);

pub const DEFAULT: Variant = Variant {
    bank: "federal",
    name: "default",
    mail_subjects: &["Federal Bank Credit Card Statement"],
    mail_body: &[],
    layout: Some(EDGE_FAMILY),
};

pub const EDGE: Variant = Variant {
    bank: "federal",
    name: "edge",
    mail_subjects: &["Edge Federal Bank Credit Card Statement"],
    mail_body: &[],
    layout: Some(Layout {
        clean: |raw| clean_edge(raw, &["IMPORTANT INFORMATION", "Issued by"]),
        rows: lines::edge_rows,
        ..EDGE_FAMILY
    }),
};

pub const SIGNET: Variant = Variant {
    bank: "federal",
    name: "signet",
    mail_subjects: &[
        "Credit Card Statement",
        "Federal Bank Credit Card Statement",
    ],
    mail_body: &["Signet"],
    layout: Some(Layout {
        clean: |raw| {
            clean(
                raw,
                &["GSTN of Federal Bank"],
                &[
                    "The following illustration will indicate",
                    "Organic Credit Cards",
                    "Transaction dispute needs to be reported",
                ],
            )
        },
        date: signet_date,
        span: |text| {
            range_after_label(text, "Statement Period", " to ")
                .complete()
                .unwrap_or_else(|| Span::until(signet_date(text)))
        },
        opening: |text| table_row(text, "Payment Due Date", 1, Column::Opening),
        closing: |text| {
            amount_on_next_line(text, "Total Amount Due (in Rs.)")
                .or_else(|| table_row(text, "Payment Due Date", 1, Column::Closing))
        },
        rows: |text| lines::rows_until(text, END, signet_line),
        ..EDGE_FAMILY
    }),
};

pub fn clean_edge(raw: &str, drop: &[&str]) -> String {
    edge::add_labels(&clean(raw, &[END], drop))
}

fn edge_span(text: &str) -> Span {
    first_range(window(text, 0, 2000), " - ").unwrap_or_default()
}

fn signet_date(text: &str) -> Option<Date> {
    date_on_label_line(text, "Statement Date")
        .or_else(|| range_after_label(text, "Statement Period", " to ").to)
        .or_else(|| edge_span(text).to)
}

fn signet_line(line: &str) -> Option<CsvRow> {
    let parts = pattern!(r"(?i)^(\d{1,2}-\d{1,2}-\d{4})\s+(.+?)\s+([\d,]+\.\d{2})\s*(Dr|Cr)$")
        .captures(line.trim())?;
    lines::row(
        parse_date(&parts[1])?,
        &parts[2],
        parse_amount(&parts[3])?,
        Direction::from_mark(Some(&parts[4])),
    )
}
