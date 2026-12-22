//! One module per bank: how to clean its text, where its balances and dates are, and how a line
//! becomes a transaction.

mod bob;
mod csb;
mod federal;
mod hdfc;
mod icici;
mod idfc;
mod indusind;
mod lines;
mod onecard;
mod pnb;
mod yes;

use jiff::ToSpan;
use jiff::civil::Date;
use networthdb_core::domains::ledger::services::CsvRow;
use networthdb_core::domains::statements::period::Period;
use networthdb_core::shared::dates::DateRange;

use crate::text::dates::Span;
use crate::workbook::Sheet;

/// A kind of card or account whose statements can be read.
pub struct Variant {
    pub bank: &'static str,
    /// `default` serves every variant that has no reader of its own.
    pub name: &'static str,
    #[expect(dead_code, reason = "for the mail sources, issue #11")]
    pub mail_subjects: &'static [&'static str],
    #[expect(dead_code, reason = "for the mail sources, issue #11")]
    pub mail_body: &'static [&'static str],
    pub layout: Layout,
}

/// The functions that read one kind of statement. All but `clean` take the cleaned text.
#[derive(Clone, Copy)]
pub struct Layout {
    pub clean: fn(&str) -> String,
    pub annual: fn(&str) -> Annual,
    /// The day the statement was made.
    pub date: fn(&str) -> Option<Date>,
    pub span: fn(&str) -> Span,
    pub opening: fn(&str) -> Option<i64>,
    pub closing: fn(&str) -> Option<i64>,
    pub rows: fn(&str) -> Vec<CsvRow>,
    /// The period of a CSV export, which has no date of its own. The flag says that it came as the
    /// statement of a year.
    pub csv_period: fn(&str, bool) -> Option<Period>,
    /// Writes a workbook as the text of a statement, for a bank that sends them.
    pub workbook: Option<fn(&Sheet, bool) -> String>,
}

/// Whether a statement sums up a year.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Annual {
    No,
    /// The text does not say which year.
    Unknown,
    Year(DateRange),
}

/// What a statement says about itself.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Parsed {
    pub period: Option<Period>,
    pub span: Span,
    pub opening: Option<i64>,
    pub closing: Option<i64>,
    pub rows: Vec<CsvRow>,
}

impl Layout {
    /// The parts that most banks share.
    const fn new(
        date: fn(&str) -> Option<Date>,
        span: fn(&str) -> Span,
        opening: fn(&str) -> Option<i64>,
        closing: fn(&str) -> Option<i64>,
        rows: fn(&str) -> Vec<CsvRow>,
    ) -> Self {
        Self {
            clean: |raw| crate::text::clean::clean(raw, &[], &[]),
            annual: |_| Annual::No,
            date,
            span,
            opening,
            closing,
            rows,
            csv_period: |_, _| None,
            workbook: None,
        }
    }

    pub fn parse(&self, text: &str, annual: bool) -> Parsed {
        Parsed {
            period: (self.csv_period)(text, annual).or_else(|| self.period(text)),
            span: (self.span)(text),
            opening: (self.opening)(text),
            closing: (self.closing)(text),
            rows: (self.rows)(text),
        }
    }

    fn period(&self, text: &str) -> Option<Period> {
        match (self.annual)(text) {
            Annual::No => (self.date)(text).map(|date| {
                // A statement arrives after the month it covers.
                Period::Month(date.first_of_month().saturating_sub(1.month()))
            }),
            Annual::Unknown => None,
            Annual::Year(range) => Some(Period::fiscal_year_of(range)),
        }
    }
}

/// The variants of every bank.
pub static VARIANTS: [Variant; 27] = [
    bob::DEFAULT,
    bob::EASY,
    csb::DEFAULT,
    csb::EDGE,
    federal::DEFAULT,
    federal::EDGE,
    federal::SIGNET,
    hdfc::DEFAULT,
    hdfc::DINERS_PRIVILEGE,
    hdfc::REGALIA,
    hdfc::REGALIA_GOLD,
    hdfc::SWIGGY,
    hdfc::TATA_NEU_INFINITY,
    icici::DEFAULT,
    icici::AMAZON,
    icici::CORAL,
    icici::PLATINUM,
    idfc::DEFAULT,
    idfc::WOW,
    indusind::DEFAULT,
    indusind::AMEX_EPAY,
    indusind::AURAEDGE,
    onecard::DEFAULT,
    pnb::DEFAULT,
    pnb::PLATINUM,
    yes::DEFAULT,
    yes::ACE,
];

/// The reader of a variant, or the one of its bank.
pub fn find(bank: &str, variant: Option<&str>) -> Option<&'static Variant> {
    let of_bank = || {
        VARIANTS
            .iter()
            .filter(|entry| entry.bank.eq_ignore_ascii_case(bank.trim()))
    };
    let variant = variant.map_or("default", str::trim);
    of_bank()
        .find(|entry| entry.name.eq_ignore_ascii_case(variant))
        .or_else(|| of_bank().find(|entry| entry.name == "default"))
}

#[cfg(test)]
mod tests;
