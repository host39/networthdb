use jiff::civil::Date;
use networthdb_core::domains::ledger::services::CsvRow;
use networthdb_core::shared::dates::DateRange;

use crate::banks::lines::Direction;
use crate::banks::{Annual, Layout, Variant, lines};
use crate::text::amounts::{Numbers, amounts_in, parse_amount};
use crate::text::clean::clean;
use crate::text::dates::{
    Span, date_after_label, date_on_label_line, month_before, month_by_name, parse_date, range_near,
};
use crate::text::labels::{after_label, find_label};
use crate::text::tables::{Column, table_column, table_row};
use crate::text::{filled_lines, pattern, window_before};

const NOTICES: [&str; 17] = [
    "Benefits on your card",
    "IMPORTANT INFORMATION",
    "Your Card Control Setting",
    "Purchase Indicator / Insights",
    "Offers on your card",
    "Important Information",
    "Useful Links",
    "To update your personal details, please write a letter to",
    "In case you wish to update the personal details",
    "Note : The  Available Credit Limit",
    "If the  Minimum Amount Due",
    "To Hotlist your Credit Card",
    "To Hotlist your credit card",
    "Credit Information Companies",
    "Making only the minimum payment every month",
    "Statement and Payment MITC",
    "with Credit Information Companies",
];
const YEAR_SUBJECT: &str = "HDFC BANK Credit Card Year End Statement Summary";

const LAYOUT: Layout = Layout {
    clean: |raw| clean(raw, &["Reward Points Summary"], &NOTICES),
    annual,
    ..Layout::new(
        date,
        span,
        |text| {
            monthly(text)?;
            summary_row(text)
                .map(|(opening, _)| opening)
                .or_else(|| table_column(text, "Account Summary", "Opening Balance", 2000))
                .or_else(|| table_row(text, "Account Summary", 1, Column::Opening))
                .or_else(|| dues_opening(text))
        },
        |text| {
            monthly(text)?;
            summary_row(text)
                .map(|(_, closing)| closing)
                .or_else(|| table_column(text, "Account Summary", "Total Dues", 2000))
                .or_else(|| table_row(text, "Account Summary", 1, Column::Closing))
                .or_else(|| dues_closing(text))
        },
        rows,
    )
};

pub const DEFAULT: Variant = Variant {
    bank: "hdfc",
    name: "default",
    mail_subjects: &["HDFC Bank Credit Card Statement", YEAR_SUBJECT],
    mail_body: &[],
    layout: Some(LAYOUT),
};

pub const DINERS_PRIVILEGE: Variant = Variant {
    name: "diners-privilege",
    mail_subjects: &[
        "Your HDFC Bank - Diners Club International Credit Card Statement",
        "Your HDFC Bank - Diners Privilege Credit Card Statement",
        YEAR_SUBJECT,
    ],
    ..DEFAULT
};

pub const REGALIA: Variant = Variant {
    name: "regalia",
    mail_subjects: &[
        "Your HDFC Bank - Regalia MasterCard Credit Card Statement",
        YEAR_SUBJECT,
    ],
    ..DEFAULT
};

pub const REGALIA_GOLD: Variant = Variant {
    name: "regalia-gold",
    mail_subjects: &[
        "Your HDFC Bank - HDFC Bank Regalia Gold Credit Card Statement",
        YEAR_SUBJECT,
    ],
    ..DEFAULT
};

pub const SWIGGY: Variant = Variant {
    name: "swiggy",
    mail_subjects: &["Swiggy HDFC Bank Credit Card Statement", YEAR_SUBJECT],
    ..DEFAULT
};

pub const TATA_NEU_INFINITY: Variant = Variant {
    name: "tata-neu-infinity",
    mail_subjects: &[
        "Your HDFC Bank - Tata Neu Infinity HDFC Bank Credit Card Statement",
        YEAR_SUBJECT,
    ],
    layout: Some(Layout {
        clean: |raw| {
            let text = clean(raw, &["Bonus NeuCoins Summary"], &NOTICES);
            crate::text::clean::remove(
                &text,
                &[
                    "NeuCoins with Bank Opening NeuCoins",
                    "Eligible for EMI",
                    "CONVERT TO EMI",
                ],
            )
        },
        ..LAYOUT
    }),
    ..DEFAULT
};

pub fn annual(text: &str) -> Annual {
    let lower = text.to_ascii_lowercase();
    let months =
        pattern!(r"(?i)period from\s+([A-Z]+)-(\d{4}|\d{2})\s+to\s+([A-Z]+)-(\d{4}|\d{2})\b")
            .captures(text);
    let is_annual = lower.contains("year end statement")
        && lower.contains("account summary for the period from")
        || months.is_some()
            && (lower.contains("year end statement") || lower.contains("account summary"));
    if !is_annual {
        return Annual::No;
    }
    let month = |name: &str, year: &str| {
        let year: i16 = year.parse().ok()?;
        let year = if year < 100 { 2000 + year } else { year };
        Date::new(year, month_by_name(name)?, 1).ok()
    };
    months
        .and_then(|months| {
            Some(DateRange {
                from: month(&months[1], &months[2])?,
                to: month(&months[3], &months[4])?.last_of_month(),
            })
        })
        .map_or(Annual::Unknown, Annual::Year)
}

/// The statement of a year has no balances.
fn monthly(text: &str) -> Option<()> {
    (annual(text) == Annual::No).then_some(())
}

fn date(text: &str) -> Option<Date> {
    if let Annual::Year(range) = annual(text) {
        return Some(range.to);
    }
    date_on_label_line(text, "Statement Date")
        .or_else(|| date_after_label(text, "Statement Date"))
        .or_else(|| date_after_label(text, "Address"))
        .or_else(|| range_near(text, "Billing Period", " - ")?.to)
}

/// Older statements only print the day they end; the period before it is a month.
fn span(text: &str) -> Span {
    if let Annual::Year(range) = annual(text) {
        return Span::new(range.from, range.to);
    }
    range_near(text, "Billing Period", " - ")
        .or_else(|| date(text).map(|end| Span::new(month_before(end), end)))
        .unwrap_or_default()
}

/// The first and the last amount below `Account Summary`.
fn summary_row(text: &str) -> Option<(i64, i64)> {
    let amounts = filled_lines(after_label(text, "Account Summary", 1200)?)
        .map(|line| amounts_in(line, Numbers::Any))
        .find(|amounts| amounts.len() >= 3)?;
    Some((amounts.first()?.amount, amounts.last()?.amount))
}

/// Statements since 2025 print an equation: the dues before, payments, purchases and what is due.
/// The dues before are the first amount in it or stand alone above it.
fn dues_opening(text: &str) -> Option<i64> {
    let mut alone = None;
    for line in filled_lines(after_label(text, "PREVIOUS STATEMENT DUES", 600)?) {
        let amounts = amounts_in(line, Numbers::Any);
        let Some(first) = amounts.first().map(|found| found.amount) else {
            continue;
        };
        if let Some((_, result)) = line.split_once('=') {
            let has_result = !amounts_in(result, Numbers::Any).is_empty();
            return alone.filter(|_| has_result).or(Some(first));
        }
        match amounts.len() {
            1 => alone = Some(first),
            2 => {}
            _ => return Some(first),
        }
    }
    alone
}

fn dues_closing(text: &str) -> Option<i64> {
    let result = after_label(text, "PREVIOUS STATEMENT DUES", 600)?
        .split('\n')
        .filter_map(|line| line.split_once('='))
        .find_map(|(_, result)| amounts_in(result, Numbers::Any).first().copied());
    if let Some(result) = result {
        return Some(result.amount);
    }
    let label = find_label(text, "TOTAL AMOUNT DUE")?;
    // A notice about paying less than the `Total Amount Due`.
    if pattern!(r"(?i)(?:than|the|less)\s+['\x22]?\s*$").is_match(window_before(
        text,
        label.start,
        40,
    )) {
        return None;
    }
    filled_lines(after_label(text, "TOTAL AMOUNT DUE", 400)?)
        .find_map(|line| amounts_in(line, Numbers::Any).first().copied())
        .map(|found| found.amount)
}

fn rows(text: &str) -> Vec<CsvRow> {
    let text = joined_lines(text);
    let has_points = pattern!(r"(?i)Feature\s+Reward[\s\S]{0,160}?Points").is_match(&text);
    let of = |read: &dyn Fn(&str) -> Option<CsvRow>| -> Vec<CsvRow> {
        text.split('\n').filter_map(read).collect()
    };
    [
        of(&annual_line),
        of(&|line| monthly_line(line, has_points)),
        of(&timed_line),
    ]
    .concat()
}

fn annual_line(line: &str) -> Option<CsvRow> {
    let parts = pattern!(r"(?i)^(\d{1,2}-[A-Z]{3}-\d{4})\s+(.+?)\s+([\d,]+\.\d{2})\s+(DR|CR)\b")
        .captures(line)?;
    lines::row(
        parse_date(&parts[1])?,
        &parts[2],
        parse_amount(&parts[3])?,
        Direction::from_mark(Some(&parts[4])),
    )
}

fn monthly_line(line: &str, has_points: bool) -> Option<CsvRow> {
    let parts = pattern!(
        r"(?i)^(?:\s*null\s+)?\s*(\d{1,2}/\d{1,2}/\d{4})(?:\s+\d{1,2}:\d{2}:\d{2})?\s+(.+?)\s+([\d,]+\.\d{2})\s*(Cr|Dr)?\s*$"
    )
    .captures(line)?;
    let mut description = parts[2].trim().to_owned();
    if has_points {
        // Reward points, then what a purchase abroad cost there.
        for column in [
            pattern!(r"\s+\d{1,7}$"),
            pattern!(r"\s+[A-Z]{3}\s+[\d,]+\.\d{2}\s*$"),
        ] {
            description = column.replace(&description, "").trim().to_owned();
        }
    }
    lines::row(
        parse_date(&parts[1])?,
        without_amount(&description)?,
        parse_amount(&parts[3])?,
        Direction::from_mark(parts.get(4).map(|mark| mark.as_str())),
    )
}

/// `30/07/2026| 00:00 SHOP + C 99.99 l`, where `C` is the rupee sign and `+` marks a credit.
fn timed_line(line: &str) -> Option<CsvRow> {
    let parts = timed(line)?;
    let direction = if parts.get(3).is_some() {
        Direction::Credit
    } else {
        Direction::Debit
    };
    lines::row(
        parse_date(&parts[1])?,
        without_amount(parts[2].trim()).filter(|text| *text != "+")?,
        parse_amount(&parts[4])?,
        direction,
    )
}

fn timed(line: &str) -> Option<regex::Captures<'_>> {
    pattern!(
        r"(?i)^\s*(\d{1,2}/\d{1,2}/\d{4})\|\s*\d{1,2}:\d{2}\s+(.+?)\s+(\+)?\s*C\s+([\d,]+\.\d{2})(?:\s+\S+)?\s*$"
    )
    .captures(line)
}

/// A line that is only numbers is the row of the summary.
fn without_amount(description: &str) -> Option<&str> {
    (!pattern!(r"^-?[\d,]+\.\d{2}$").is_match(description)).then_some(description)
}

fn time_prefix(line: &str) -> Option<&str> {
    pattern!(r"^\s*\d{1,2}/\d{1,2}/\d{4}\|\s*\d{1,2}:\d{2}\b")
        .find(line)
        .map(|prefix| prefix.as_str())
}

fn amount_tail(line: &str) -> Option<&str> {
    pattern!(r"(?i)(?:\+)?\s*C\s+[\d,]+\.\d{2}(?:\s+\S+)?\s*$")
        .find(line)
        .map(|tail| tail.as_str())
}

/// Puts transactions with a time back on one line. Extraction leaves the rest of a long
/// description below, or the whole description above the date and the amount.
fn joined_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut joined: Vec<String> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let next = lines.get(index + 1).copied().unwrap_or_default();
        let after = lines.get(index + 2).copied().unwrap_or_default();
        if time_prefix(line).is_some()
            && timed(line).is_none()
            && time_prefix(next).is_none()
            && !is_heading(next)
            && amount_tail(next.trim()).is_some()
        {
            joined.push(format!("{} {}", line.trim_end(), next.trim()));
            index += 2;
        } else if let Some((time, amount)) = only_amount(next).filter(|_| is_description(line)) {
            let rest = time_prefix(after)
                .filter(|_| amount_tail(after).is_none())
                .map(|time| pattern!(r"(?i)\s+l\s*$").replace(&after[time.len()..], ""))
                .filter(|rest| !rest.trim().is_empty());
            index += if rest.is_some() { 3 } else { 2 };
            let words = [line, rest.as_deref().unwrap_or_default()].join(" ");
            let words: Vec<&str> = words.split_whitespace().collect();
            joined.push(format!("{time} {} {amount}", words.join(" ")));
        } else {
            joined.push(line.to_owned());
            index += 1;
        }
    }
    joined.join("\n")
}

/// The time and the amount of a line without a description.
fn only_amount(line: &str) -> Option<(&str, &str)> {
    let time = time_prefix(line)?;
    let amount = amount_tail(line)?;
    let between = line[time.len()..]
        .trim_end()
        .strip_suffix(amount.trim_end())?;
    ["", "+"]
        .contains(&between.trim())
        .then_some((time.trim(), amount.trim()))
}

fn is_description(line: &str) -> bool {
    let line = line.trim();
    line.contains(|letter: char| letter.is_ascii_alphabetic())
        && time_prefix(line).is_none()
        && !is_heading(line)
        && !pattern!(r"(?i)\[CKYC ID\s*:").is_match(line)
        && amount_tail(line).is_none()
}

fn is_heading(line: &str) -> bool {
    pattern!(
        r"(?i)^(?:Domestic Transactions|DATE\s*&\s*TIME|IMPORTANT INFORMATION|Reward Points|Benefits on your card)\b"
    )
    .is_match(line.trim())
}
