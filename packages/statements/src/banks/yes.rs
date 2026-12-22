use networthdb_core::domains::ledger::services::CsvRow;

use crate::banks::{Layout, Variant, lines};
use crate::text::clean::clean;
use crate::text::dates::{Span, date_on_label_line, range_near};
use crate::text::pattern;
use crate::text::tables::amount_on_next_line;

const NOTICES: [&str; 16] = [
    "Your Reward Points Summary",
    "To redeem your Reward Points",
    "Important information :",
    "Important Information:",
    "Presenting EMI facility through e-Statements",
    "SMS  Help  space",
    "Important Safety Instructions",
    "Dear Cardmember,",
    "Making only the minimum payment every month",
    "from a wide range of options, please visit",
    "Simply click on the highlighted transactions",
    "YES TOUCH PhoneBanking Number",
    "At YES BANK, maintaining confidentiality",
    "Please click here for the Most Important Terms and Conditions",
    "YES BANK Credit Cards GSTIN",
    "Basis RBI circular on",
];

const LAYOUT: Layout = Layout {
    clean: |raw| {
        clean(
            raw,
            &["------------------End of the Statement------------------"],
            &NOTICES,
        )
    },
    ..Layout::new(
        |text| date_on_label_line(text, "Statement Date :").or_else(|| span(text).to),
        span,
        |text| amount_on_next_line(text, "Previous Balance :"),
        |text| amount_on_next_line(text, "Total Amount Due:"),
        rows,
    )
};

pub const DEFAULT: Variant = Variant {
    bank: "yes",
    name: "default",
    mail_subjects: &["Your YES_BANK"],
    mail_body: &[],
    layout: Some(LAYOUT),
};

pub const ACE: Variant = Variant {
    bank: "yes",
    name: "ace",
    mail_subjects: &["Your YES_BANK_ACE Rupay Credit Card E-Statement"],
    mail_body: &[],
    layout: Some(LAYOUT),
};

fn span(text: &str) -> Span {
    range_near(text, "Statement Period", " To ").unwrap_or_default()
}

/// A long description stands on the line above the date and the amount.
fn rows(text: &str) -> Vec<CsvRow> {
    let mut rows = Vec::new();
    let mut description: Option<&str> = None;
    for line in text.split('\n').map(str::trim) {
        let date = pattern!(r"^\d{1,2}/\d{1,2}/\d{4}\b").find(line);
        if line.to_ascii_lowercase().contains("nil transaction")
            || line.to_ascii_uppercase().starts_with("TOTAL")
            || line.contains(" To ")
        {
            description = None;
        } else if lines::has_direction(line) {
            let above = description.take();
            rows.extend(lines::dated_line(line).or_else(|| {
                let date = date?.as_str();
                let amount = line[date.len()..].trim();
                lines::dated_line(&format!("{date} {} {amount}", above?))
            }));
        } else if date.is_none() && line.contains(|letter: char| letter.is_ascii_alphabetic()) {
            description = Some(line);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_description_from_the_line_above() {
        let rows = rows(
            "SHOP IN A LONG STREET\n01/05/2024 10.00 Dr\nTotal\n02/05/2024 5.00 Cr\n03/05/2024 PAYMENT 20.00 Cr",
        );
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.description.as_str(), row.change))
            .collect();
        assert_eq!(rows, [("SHOP IN A LONG STREET", -1000), ("PAYMENT", 2000)]);
    }
}
