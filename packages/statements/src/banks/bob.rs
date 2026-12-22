use jiff::civil::date;
use networthdb_core::domains::ledger::services::CsvRow;
use networthdb_core::shared::dates::DateRange;

use crate::banks::lines::Direction;
use crate::banks::{Annual, Layout, Variant, lines};
use crate::text::amounts::parse_amount;
use crate::text::clean::{remove, sanitize, trim};
use crate::text::dates::{Span, date_on_label_line, first_range, parse_date, range_after_label};
use crate::text::tables::{Column, table_column, table_row};
use crate::text::{pattern, window};
use crate::workbook::Sheet;

/// The bank only sends the statement of a year as a workbook, whose text starts with this.
const ANNUAL: &str = "Annual Statement : yes";
const YEAR_DAYS: i32 = 300;
const REWARDS: &str = "Reward Summary at Card Level";
const NOTICES: [&str; 15] = [
    "Please register your Mobile No. & E-Mail ID",
    "Please register your Mobile No. and Email ID",
    "Please register your Mobile Number & Email ID",
    "Loan Summary",
    "GO DIGITAL to SELF-SERVICE",
    "YOUR CONVENIENCE IS OUR PRIORITY",
    "Did You Know",
    "SCHEDULE OF CHARGES",
    "IMPORTANT",
    "CIBIL Information",
    "Billing Dispute Resolution",
    "For T&C & details on Fee/charges",
    "Important Security Update for Your BOBCARD",
    "via the BOBCARD mobile app or portal",
    "Clickheretoknowmore",
];

const LAYOUT: Layout = Layout {
    clean,
    annual,
    workbook: Some(workbook_text),
    ..Layout::new(
        |text| {
            date_on_label_line(text, "Statement Date :")
                .or_else(|| range_after_label(text, "Statement Period :", " to ").to)
                .or_else(|| first_range(window(text, 0, 500), " To ")?.to)
        },
        span,
        |text| balance(text, Column::Opening),
        |text| balance(text, Column::Closing),
        rows,
    )
};

pub const DEFAULT: Variant = Variant {
    bank: "bob",
    name: "default",
    mail_subjects: &[
        "E-statement for your BOB",
        "E-statement for your BOBCARD",
        "Duplicate Statement from BOB Card",
    ],
    mail_body: &[],
    layout: LAYOUT,
};

pub const EASY: Variant = Variant {
    name: "easy",
    mail_subjects: &[
        "E-statement for your BOB EASY credit card ending in",
        "E-statement for your BOBCARD EASY credit card ending in",
        "E-statement for your BOBCARD RUPAY EASY credit card ending",
        "Duplicate Statement from BOB Card",
    ],
    layout: Layout {
        clean: |raw| remove(&clean(raw), &NOTICES),
        ..LAYOUT
    },
    ..DEFAULT
};

/// Extraction joins the end of one line with the start of the next.
fn split_lines(text: &str) -> String {
    let text = pattern!(r"(?i)(\)|DR|CR)(\d{1,2}/\d{1,2}/\d{4})").replace_all(text, "$1\n$2");
    pattern!(r"(?i)Page \d+ of \d+|Transaction Details|Reward Summary at Card Level")
        .replace_all(&text, "\n$0")
        .into_owned()
}

fn clean(raw: &str) -> String {
    let text = split_lines(raw);
    // The first page of several does not end the statement.
    let end: &[&str] = if pattern!(r"(?i)\bPage\s+2\s+of\s+\d+").is_match(&text) {
        &[]
    } else {
        &[REWARDS, "Page 1 of"]
    };
    let text = trim(&text, "", end);
    let lines: Vec<&str> = text
        .split('\n')
        .filter(|line| {
            !line.contains(REWARDS) && !pattern!(r"(?i)\bPage\s+\d+\s+of\s+\d+\b").is_match(line)
        })
        .collect();
    sanitize(&lines.join("\n"))
}

fn annual(text: &str) -> Annual {
    if !text.contains(ANNUAL) {
        return Annual::No;
    }
    let range = year_span(text).or_else(|| {
        let year = (LAYOUT.date)(text)?.year();
        Some(DateRange {
            from: date(year, 1, 1),
            to: date(year, 12, 31),
        })
    });
    range.map_or(Annual::Unknown, Annual::Year)
}

fn year_span(text: &str) -> Option<DateRange> {
    let span = span(text);
    let (from, to) = (span.from?, span.to?);
    ((to - from).get_days() > YEAR_DAYS).then_some(DateRange { from, to })
}

fn span(text: &str) -> Span {
    range_after_label(text, "Statement Period :", " to ")
        .complete()
        .or_else(|| first_range(window(text, 0, 500), " To "))
        .unwrap_or_else(|| Span::until((LAYOUT.date)(text)))
}

fn balance(text: &str, column: Column) -> Option<i64> {
    let label = match column {
        Column::Opening => "Opening Balance",
        Column::Closing => "Closing Balance",
    };
    let of = |balances: Option<regex::Captures<'_>>| {
        let balances = balances?;
        parse_amount(match column {
            Column::Opening => &balances[1],
            Column::Closing => &balances[2],
        })
    };
    let summary = pattern!(
        r"(?i)Purchases/Debits[^\n]*\n\s*(-?[\d,]+\.\d{2}|\.00)(?:\s+(?:-?[\d,]+\.\d{2}|\.00)){2}\s+(-?[\d,]+\.\d{2})"
    );
    let glance = pattern!(
        r"(?i)This Month s Statement At A Glance[\s\S]*?Closing Balance\s+(-?[\d,]+\.\d{2})\s+[\d,.-]+\s+[\d,.-]+\s+(-?[\d,]+\.\d{2})"
    );
    of(summary.captures(text))
        .or_else(|| of(glance.captures(text)))
        .or_else(|| table_column(text, "Account Summary", label, 2000))
        .or_else(|| table_column(text, "This Month's Statement At A Glance", label, 2000))
        .or_else(|| table_column(text, "This Month s Statement At A Glance", label, 2000))
        .or_else(|| table_row(text, "GST No:", 2, column))
        .or_else(|| table_row(text, "GST No:", 1, column))
}

fn rows(text: &str) -> Vec<CsvRow> {
    let text = split_lines(text);
    let mut rows: Vec<CsvRow> = Vec::new();
    // Date, reference, description, reward points, the amount abroad and the amount.
    let with_reference = pattern!(
        r"(?i)(\d{1,2}/\d{1,2}/\d{4})\s+(\S+)\s+(.+?)(?:\s+-?\d+)*\s+INR\s+[\d,]+\.\d{2}\s+([\d,]+\.\d{2})\s*(DR|CR)"
    );
    // Payments of bills have neither a reference nor points.
    let direct = pattern!(
        r"(?i)(\d{1,2}/\d{1,2}/\d{4})\s+(\S+)\s+INR\s+[\d,]+\.\d{2}\s+([\d,]+\.\d{2})\s*(DR|CR)"
    );
    let referenced = with_reference
        .captures_iter(&text)
        .filter(|parts| &parts[2] != "BBPS-PAYMENT")
        .filter_map(|parts| {
            let mut row = row(&parts[1], &parts[3], &parts[4], &parts[5])?;
            row.ref_no = Some(parts[2].to_owned());
            Some(row)
        });
    let direct = direct
        .captures_iter(&text)
        .filter_map(|parts| row(&parts[1], &parts[2], &parts[3], &parts[4]));
    for row in referenced.chain(direct) {
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows
}

fn row(day: &str, description: &str, amount: &str, mark: &str) -> Option<CsvRow> {
    lines::row(
        parse_date(day)?,
        description,
        parse_amount(amount)?,
        Direction::from_mark(Some(mark)),
    )
}

fn workbook_text(sheet: &Sheet, annual: bool) -> String {
    let mut lines = Vec::new();
    for (label, names) in [
        ("Statement Date", "Statement Date :"),
        ("Statement Period", "Statement Period :"),
    ] {
        let value = sheet.value(label);
        if !value.is_empty() {
            let value = sheet_day(&value).unwrap_or(value);
            let value = pattern!(r"(?i)\s+to\s+")
                .replace(&value, " to ")
                .into_owned();
            lines.push(format!("{names} {value}"));
        }
    }
    let balances = [
        "Opening Balance",
        "Payment/Credits",
        "New Purchases/Debits",
        "Closing Balance",
    ]
    .map(|label| sheet.value(label));
    if balances.iter().any(|value| !value.is_empty()) {
        lines.push("Purchases/Debits".to_owned());
        lines.push(
            balances
                .map(|value| sheet_amount(&value).unwrap_or_else(|| "0.00".to_owned()))
                .join(" "),
        );
    }
    lines.extend(sheet_rows(sheet));
    let text = lines.join("\n");
    let names_year = |name: &String| pattern!(r"(?i)annual|^fy\d").is_match(name);
    if annual || sheet.names.iter().any(names_year) || year_span(&text).is_some() {
        format!("{ANNUAL}\n{text}")
    } else {
        text
    }
}

fn sheet_rows(sheet: &Sheet) -> Vec<String> {
    let required = ["date", "particulars", "amount", "txn type"];
    let is = |cell: &str, label: &str| cell.eq_ignore_ascii_case(label);
    let mut rows = sheet.rows();
    let Some(header) = rows.find(|row| {
        required
            .iter()
            .all(|label| row.values().any(|cell| is(cell, label)))
    }) else {
        return Vec::new();
    };
    let column = |label: &str| {
        header
            .iter()
            .find(|(_, cell)| is(cell, label))
            .map(|(column, _)| *column)
    };
    let columns = [
        "date",
        "ref. no.",
        "particulars",
        "reward points",
        "source currency",
        "source amt.",
        "amount",
        "txn type",
    ]
    .map(column);
    rows.take_while(|row| {
        !row.values()
            .any(|cell| cell.to_lowercase().contains("reward summary"))
    })
    .filter_map(|row| {
        let [
            day,
            reference,
            particulars,
            points,
            currency,
            abroad,
            amount,
            mark,
        ] = columns.map(|column| {
            column
                .and_then(|column| row.get(&column))
                .map_or("", String::as_str)
        });
        let day = sheet_day(day).unwrap_or_else(|| day.to_owned());
        let amount = sheet_amount(amount)?;
        let is_mark = is(mark, "DR") || is(mark, "CR");
        if particulars.is_empty() || !is_mark || parse_date(&day).is_none() {
            return None;
        }
        let abroad = sheet_amount(abroad).unwrap_or_else(|| amount.clone());
        let currency = if currency.is_empty() { "INR" } else { currency };
        let words = [
            &day,
            reference,
            particulars,
            points,
            currency,
            &abroad,
            &amount,
            mark,
        ];
        let words: Vec<&str> = words.into_iter().filter(|word| !word.is_empty()).collect();
        Some(words.join(" "))
    })
    .collect()
}

/// Workbooks count days from the end of 1899.
fn sheet_day(value: &str) -> Option<String> {
    let days: f64 = value.parse().ok()?;
    let plausible = (20_000.0..80_000.0).contains(&days);
    let day = date(1899, 12, 30).checked_add(jiff::Span::new().days(days as i64));
    day.ok()
        .filter(|_| plausible)
        .map(|day| day.strftime("%d/%m/%Y").to_string())
}

fn sheet_amount(value: &str) -> Option<String> {
    let amount: f64 = value.replace(',', "").trim().parse().ok()?;
    amount.is_finite().then(|| format!("{amount:.2}"))
}
