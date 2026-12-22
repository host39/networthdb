//! Reads statements by the headings of their table, whatever the bank: the columns tell the date,
//! the amount and the balance of a row apart. The text readers in [`crate::banks`] are for
//! statements whose text has lost its columns or never had them.

mod account;
mod card;
mod columns;
mod money;
mod rows;

use networthdb_core::domains::ledger::services::CsvRow;

pub use account::parse as account;
pub use card::parse as card;

use crate::grid::Line;
use crate::tables::rows::Entry;
use crate::text::dates::{Span, ranges_in};

/// The range that the text prints and that holds every row.
fn printed_span(pages: &[Vec<Line>], entries: &[Entry]) -> Option<Span> {
    let text = crate::grid::text(pages);
    ranges_in(&text)
        .into_iter()
        .find(|range| entries.iter().all(|entry| range.contains(entry.date)))
        .map(|range| Span::new(range.from, range.to))
}

fn row(entry: Entry, change: i64) -> Option<CsvRow> {
    (change != 0).then(|| CsvRow {
        date: entry.date,
        // Some rows say nothing but their amount.
        description: match entry.description.as_str() {
            "" if change > 0 => "Credit".to_owned(),
            "" => "Debit".to_owned(),
            _ => entry.description,
        },
        ref_no: entry.reference,
        change,
    })
}

#[cfg(test)]
mod tests;
