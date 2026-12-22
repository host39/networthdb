//! Statements of savings, current and other bank accounts. They print the balance after each
//! transaction, which proves every row: what does not add up is refused instead of guessed.

use networthdb_core::domains::statements::period::{Period, months_in};
use networthdb_core::shared::dates::DateRange;

use crate::banks::Parsed;
use crate::error::FileError;
use crate::grid::Line;
use crate::tables::rows::{Entry, Table, table};
use crate::tables::{printed_span, row};

/// The days that a statement of one month and of one year can have.
const MONTH_DAYS: i32 = 31;
const YEAR_DAYS: std::ops::RangeInclusive<i32> = 350..=366;

pub fn parse(pages: &[Vec<Line>]) -> Result<Parsed, FileError> {
    let table = table(pages, None)?;
    let span = printed_span(pages, &table.entries);
    let Table {
        mut entries,
        openings,
        closing,
        others,
    } = table;
    let days = entries.iter().map(|entry| entry.date);
    let range = match span.and_then(|span| span.from.zip(span.to)) {
        Some((from, to)) => Some(DateRange { from, to }),
        None => (days.clone().min().zip(days.max())).map(|(from, to)| DateRange { from, to }),
    };
    let last = entries.len();
    let opening = openings
        .iter()
        .find(|(place, _)| [0, last].contains(place))
        .map(|(_, balance)| *balance);
    let proof = prove(&mut entries, opening, &others)?;
    let total: i64 = proof.changes.iter().sum();
    let ending = proof.opening.map(|opening| opening + total);
    // Rows at the end can be missing without a gap in the balances.
    if ending
        .zip(closing)
        .is_some_and(|(ending, closing)| ending != closing)
    {
        return Err(FileError::Contradiction);
    }
    Ok(Parsed {
        period: range.and_then(period),
        span: span.unwrap_or_default(),
        opening: proof.opening,
        closing: ending,
        rows: entries
            .into_iter()
            .zip(proof.changes)
            .filter_map(|(entry, change)| row(entry, change))
            .collect(),
    })
}

/// What every entry did to the balance, in the order they happened.
struct Proof {
    opening: Option<i64>,
    changes: Vec<i64>,
}

/// The month with the most days of the range, or the year it covers. `None` for a range that is
/// neither, which only its owner can name.
fn period(range: DateRange) -> Option<Period> {
    let days = (range.to - range.from).get_days() + 1;
    let days_in = |month: jiff::civil::Date| {
        let (from, to) = (range.from.max(month), range.to.min(month.last_of_month()));
        (to - from).get_days()
    };
    if days <= MONTH_DAYS {
        return months_in(range)
            .max_by_key(|month| days_in(*month))
            .map(Period::Month);
    }
    let calendar = Period::CalendarYear(range.from.year());
    YEAR_DAYS.contains(&days).then(|| {
        if calendar.range() == range {
            calendar
        } else {
            Period::fiscal_year_of(range)
        }
    })
}

/// Puts the entries in the order they happened and finds out what each did to the balance.
fn prove(entries: &mut [Entry], opening: Option<i64>, others: &[i64]) -> Result<Proof, FileError> {
    // Without balances, the columns are all there is to go by.
    if entries.iter().all(|entry| entry.balance.is_none()) {
        let ends = entries.first().zip(entries.last());
        if ends.is_some_and(|(first, last)| first.date > last.date) {
            entries.reverse();
        }
        let changes = entries.iter().map(|entry| entry.change);
        return Ok(Proof {
            opening,
            changes: changes
                .collect::<Option<_>>()
                .ok_or(FileError::Contradiction)?,
        });
    }
    // Some banks print the newest transaction first.
    for read in [one_by_one, by_day] {
        for _ in 0..2 {
            if let Some(proof) = read(entries, opening, others) {
                return Ok(proof);
            }
            entries.reverse();
        }
    }
    Err(FileError::Contradiction)
}

/// Follows the balance from row to row.
fn one_by_one(entries: &[Entry], opening: Option<i64>, others: &[i64]) -> Option<Proof> {
    let opening = opening.or_else(|| {
        let first = entries.first()?;
        let after = first.balance?;
        if let Some(change) = first.change {
            return Some(after - change);
        }
        // One of the two is printed as the opening balance.
        let before = [after - first.amount, after + first.amount];
        match before.map(|balance| others.contains(&balance)) {
            [true, false] => Some(before[0]),
            [false, true] => Some(before[1]),
            _ => None,
        }
    })?;
    let mut balance = opening;
    let changes = entries.iter().map(|entry| {
        let change = match (entry.balance, entry.change) {
            (Some(after), None) => after - balance,
            (_, change) => change?,
        };
        balance += change;
        let is_proven = change.abs() == entry.amount.abs()
            && entry.balance.is_none_or(|after| after == balance);
        is_proven.then_some(change)
    });
    Some(Proof {
        changes: changes.collect::<Option<_>>()?,
        opening: Some(opening),
    })
}

/// For banks that print the rows of a day in another order than they counted them: each day must
/// end on one of its balances.
fn by_day(entries: &[Entry], opening: Option<i64>, _: &[i64]) -> Option<Proof> {
    let changes: Vec<i64> = entries
        .iter()
        .map(|entry| entry.change)
        .collect::<Option<_>>()?;
    let first_day = entries.first()?.date;
    let of_first_day = entries
        .iter()
        .zip(&changes)
        .take_while(|(entry, _)| entry.date == first_day)
        .filter_map(|(entry, change)| Some(entry.balance? - change));
    let mut openings = opening.map_or_else(|| of_first_day.collect(), |opening| vec![opening]);
    openings.retain(|opening| {
        let mut balance = *opening;
        let mut changes = changes.iter();
        entries
            .chunk_by(|left, right| left.date == right.date)
            .all(|day| {
                balance += changes.by_ref().take(day.len()).sum::<i64>();
                day.iter().any(|entry| entry.balance == Some(balance))
            })
    });
    // Several could end well only when nothing says which one is right.
    openings.dedup();
    match openings[..] {
        [opening] => Some(Proof {
            opening: Some(opening),
            changes,
        }),
        _ => None,
    }
}
