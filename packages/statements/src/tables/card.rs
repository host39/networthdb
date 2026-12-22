//! Statements of credit cards. Their rows have no balance to prove them, only the marks beside
//! the amounts.

use networthdb_core::domains::statements::period::Period;
use networthdb_core::shared::dates::DateRange;
use regex::Regex;

use crate::banks::Parsed;
use crate::error::FileError;
use crate::grid::{Line, Piece};
use crate::tables::money::{Money, joined, money};
use crate::tables::rows::table;
use crate::tables::{printed_span, row};
use crate::text::dates::{Span, parse_date};
use crate::text::pattern;

/// How many lines below its label a value can be.
const REACH: usize = 3;

/// `annual` says that the file covers a year.
pub fn parse(pages: &[Vec<Line>], annual: bool) -> Result<Parsed, FileError> {
    let lines: Vec<Line> = pages.iter().flatten().map(joined).collect();
    let made = value(
        &lines,
        pattern!(r"(?i)\b(?:statement(?:\s+generation)?|generation)\s+date\b"),
        3,
        parse_date,
    );
    let mut entries = table(pages, made)?.entries;
    let span = printed_span(pages, &entries).unwrap_or_else(|| Span::until(made));
    // Banks list the payments first or the newest purchase on top.
    entries.sort_by_key(|entry| entry.date);
    let days = entries.first().zip(entries.last());
    let period = if annual {
        days.map(|(first, last)| {
            Period::fiscal_year_of(DateRange {
                from: first.date,
                to: last.date,
            })
        })
    } else {
        span.to.or(made).map(Period::arriving_on)
    };
    let (opening, closing) = balances(&lines);
    Ok(Parsed {
        period,
        span,
        opening,
        closing,
        rows: entries
            .into_iter()
            .filter_map(|entry| {
                // Most banks mark only what comes in.
                let change = entry.change.unwrap_or(-entry.amount);
                row(entry, change)
            })
            .collect(),
    })
}

/// What was due before and what is due now.
fn balances(lines: &[Line]) -> (Option<i64>, Option<i64>) {
    let before = pattern!(
        r"(?i)\b(?:previous\s+(?:balance|amount\s+due|statement\s+dues)|opening\s+bal(?:ance)?)\b"
    );
    let now = pattern!(
        r"(?i)\btotal\s+(?:(?:payment|amount)\s+due|dues|outstanding)\b(?:\s*\(TAD\))?|\bclosing\s+balance\b"
    );
    // An equation: what was due, payments, purchases, fees and what is due.
    for (index, line) in lines.iter().enumerate() {
        if !before.is_match(&line.text()) {
            continue;
        }
        let row = lines[index..].iter().take(REACH + 1).find_map(|line| {
            let amounts: Vec<i64> = amounts(line).map(|(_, amount)| amount).collect();
            (amounts.len() >= 4).then_some(amounts)
        });
        if let Some(row) = row {
            return (row.first().copied(), row.last().copied());
        }
    }
    let due = |text: &str| money(text).map(due);
    (value(lines, before, 1, due), value(lines, now, 1, due))
}

/// A balance in the way of the card readers: above zero is what the owner of the card owes.
fn due(money: Money) -> i64 {
    money.change().map_or(money.amount, |change| -change)
}

fn amounts(line: &Line) -> impl Iterator<Item = (&Piece, i64)> {
    line.pieces
        .iter()
        .filter_map(|piece| Some((piece, due(money(&piece.text)?))))
}

/// The value right after the label, else the one below it. A value has at most `words` pieces.
fn value<T>(
    lines: &[Line],
    label: &Regex,
    words: usize,
    read: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    lines.iter().enumerate().find_map(|(index, line)| {
        let text = line.text();
        let label = label.find(&text)?;
        let after = text[label.end()..].trim_start_matches([' ', ':', '*', '-', '=']);
        let first: Vec<&str> = after.split(' ').take(words + 1).collect();
        let beside = (1..=first.len())
            .rev()
            .find_map(|count| read(&first[..count].join(" ")));
        beside.or_else(|| {
            let place = place(line, label.start())?;
            let below = lines[index + 1..].iter().take(REACH);
            below
                .into_iter()
                .find_map(|line| below_label(line, place, words, &read))
        })
    })
}

/// Where the piece starts that has the character at `position` of the text of its line.
fn place(line: &Line, position: usize) -> Option<f64> {
    let mut end = 0;
    let piece = line.pieces.iter().find(|piece| {
        end += piece.text.len() + 1;
        end > position
    })?;
    Some(piece.start)
}

/// The value of the line that starts nearest to the label.
fn below_label<T>(
    line: &Line,
    label: f64,
    words: usize,
    read: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let values = (0..line.pieces.len()).filter_map(|start| {
        (1..=words.min(line.pieces.len() - start))
            .rev()
            .find_map(|count| {
                let pieces = &line.pieces[start..start + count];
                let texts: Vec<&str> = pieces.iter().map(|piece| &*piece.text).collect();
                Some(((pieces[0].start - label).abs(), read(&texts.join(" "))?))
            })
    });
    values
        .min_by(|left, right| left.0.total_cmp(&right.0))
        .map(|(_, value)| value)
}
