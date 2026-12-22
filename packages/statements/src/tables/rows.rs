//! Turns the lines below the headings into transactions. A description can take several lines,
//! below the line with the date or on both sides of it.

use jiff::civil::Date;

use crate::banks::Direction;
use crate::error::FileError;
use crate::grid::{Line, Piece};
use crate::tables::columns::{Columns, Kind};
use crate::tables::money::{Money, joined, money};
use crate::text::dates::{parse_date, serial_day};
use crate::text::pattern;

/// A row of the table.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub date: Date,
    pub description: String,
    pub reference: Option<String>,
    /// As printed, so below zero only with a minus.
    pub amount: i64,
    /// Money in or out, when the column or a mark says which.
    pub change: Option<i64>,
    pub balance: Option<i64>,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Table {
    pub entries: Vec<Entry>,
    /// The balances brought forward, each with the number of entries before it.
    pub openings: Vec<(usize, i64)>,
    /// The balance that a line below the table repeats.
    pub closing: Option<i64>,
    /// The amounts outside the table.
    pub others: Vec<i64>,
}

/// A line below the headings, taken apart.
#[derive(Default)]
struct Row {
    top: f64,
    day: Option<Day>,
    /// The year of the day above, when its column is too narrow for both.
    year: Option<i16>,
    description: Vec<String>,
    reference: Vec<String>,
    amounts: Vec<(Kind, Money)>,
    mark: Option<Direction>,
    balance: Option<i64>,
    /// It has something that belongs to no column, as a footer does.
    is_stray: bool,
}

#[derive(Clone, Copy)]
enum Day {
    Whole(Date),
    WithoutYear(i8, i8),
}

/// Reads the tables of all pages. `made` is the day of the statement, for rows without a year.
pub fn table(pages: &[Vec<Line>], made: Option<Date>) -> Result<Table, FileError> {
    let mut table = Table::default();
    // A table goes on without its headings on the next page.
    let mut columns: Option<Columns> = None;
    for lines in pages {
        let lines: Vec<Line> = lines.iter().map(joined).collect();
        let mut rows = Vec::new();
        let mut index = 0;
        while index < lines.len() {
            if let Some((found, count)) = Columns::find(&lines[index..]) {
                table.add(&rows, made)?;
                rows.clear();
                columns = Some(found);
                index += count;
                continue;
            }
            let line = &lines[index];
            index += 1;
            let Some(headings) = columns.as_ref().filter(|_| !is_end(line)) else {
                if columns.take().is_some() && is_closing(line) {
                    table.closing = amounts(line).last();
                }
                table.others.extend(amounts(line));
                continue;
            };
            // A heading between the rows of several cards, or the number of the page.
            if pattern!(
                r"(?i)^(?:transactions\s+for\b|page\W+(?:no\W+)?\d+(?:\s*(?:of|/)\s*\d+)?$)"
            )
            .is_match(&line.text())
            {
                continue;
            }
            let row = Row::read(line, headings);
            if is_opening(line) {
                table.add(&rows, made)?;
                rows.clear();
                let balance = row.balance.or_else(|| amounts(line).last());
                let place = table.entries.len();
                table
                    .openings
                    .extend(balance.map(|balance| (place, balance)));
            } else {
                rows.push(row);
            }
        }
        table.add(&rows, made)?;
    }
    Ok(table)
}

fn amounts(line: &Line) -> impl DoubleEndedIterator<Item = i64> {
    line.pieces
        .iter()
        .filter(|piece| piece.text.contains('.'))
        .filter_map(|piece| money(&piece.text))
        .map(Money::balance)
}

/// What the line says after its dates.
fn words(line: &Line) -> String {
    let text = line.text();
    pattern!(r"^(?:\d{1,2}\s+[A-Za-z]{3}\s+\d{2,4}\s+|\d[\d/.-]*(?:[A-Za-z]{3}[\d/.-]*)?\s+)*")
        .replace(&text, "")
        .into_owned()
}

fn is_opening(line: &Line) -> bool {
    pattern!(
        r"(?i)^(?:opening\s+balance|(?:balance\s+)?(?:b/f|brought\s+forward)|balance\s+forward)\b"
    )
    .is_match(&words(line))
}

fn is_closing(line: &Line) -> bool {
    pattern!(r"(?i)^closing\s+balance\b").is_match(&words(line))
}

/// What follows is not part of the table, even when it has dates and amounts.
fn is_end(line: &Line) -> bool {
    let words = words(line);
    let is_total = pattern!(r"(?i)^(?:(?:grand\s+|transaction\s+)?total)\b");
    pattern!(r"(?i)^(?:statement\s+summary|account\s+summary|legends?\s*(?:used|:)|\W*end\s+of\s+(?:the\s+)?statement|statement\s+of\s+linked|rewards?\s+(?:points?\s+)?summary)")
        .is_match(&words)
        || (is_total.is_match(&words) || is_closing(line)) && amounts(line).next().is_some()
}

impl Row {
    fn read(line: &Line, columns: &Columns) -> Self {
        let mut row = Self {
            top: line.top,
            ..Self::default()
        };
        let mut index = 0;
        while index < line.pieces.len() {
            let rest = &line.pieces[index..];
            index += row.take_day(rest, columns).unwrap_or_else(|| {
                row.take(&rest[0], columns);
                1
            });
        }
        row
    }

    /// Reads a day that starts with the first piece, such as `1`, `Nov` and `2017`. The number of
    /// pieces it has, or `None` when there is none in a column of days.
    fn take_day(&mut self, pieces: &[Piece], columns: &Columns) -> Option<usize> {
        (1..=pieces.len().min(3)).rev().find_map(|count| {
            let texts: Vec<&str> = pieces[..count].iter().map(|piece| &*piece.text).collect();
            let day = day(&texts.join(" "))?;
            let place = Piece {
                start: pieces[0].start,
                end: pieces[count - 1].end,
                text: String::new(),
            };
            let place = columns.of(&place)?;
            // `12 May` in a narrow column and the first number of the next one.
            let last = columns.of(&pieces[count - 1]);
            if last.is_some_and(|last| last.is_below && last.column != place.column) {
                return None;
            }
            match place.kind {
                Kind::Date => self.day = self.day.or(Some(day)),
                Kind::ValueDate => {}
                _ => return None,
            }
            Some(count)
        })
    }

    fn take(&mut self, piece: &Piece, columns: &Columns) {
        let text = piece.text.trim();
        let place = columns.of(piece);
        let kind = place.map(|place| place.kind);
        let is_below = place.is_some_and(|place| place.is_below);
        let is_text = columns.describes(piece);
        match kind {
            Some(kind) if kind.is_money() && matches!(text, "-" | "--" | "NA") => {}
            Some(kind)
                if kind.is_money()
                    && (is_below || text.contains('.'))
                    && let Some(money) = money(text) =>
            {
                if kind == Kind::Balance {
                    self.balance = Some(money.balance());
                } else if money.amount != 0 {
                    self.amounts.push((kind, money));
                }
            }
            Some(Kind::Mark) if is_below => {
                let is_mark = pattern!(r"(?i)^(?:cr|dr|credit|debit)\.?$").is_match(text);
                let mark = is_mark.then(|| Direction::from_mark(Some(text)));
                self.mark = self.mark.or(mark);
            }
            Some(Kind::Date | Kind::ValueDate)
                if is_below && pattern!(r"^(?:19|20)\d{2}$").is_match(text) =>
            {
                self.year = text.parse().ok();
            }
            Some(Kind::Reference) if is_below || !is_text => {
                if !text.chars().all(|char| matches!(char, '-' | '0')) {
                    self.reference.push(text.to_owned());
                }
            }
            Some(Kind::Other) if is_below => {}
            _ if is_text => self.description.push(text.to_owned()),
            _ => self.is_stray = true,
        }
    }

    fn date(&self, year: Option<i16>, made: Option<Date>) -> Option<Date> {
        let (day, month) = match self.day? {
            Day::Whole(date) => return Some(date),
            Day::WithoutYear(day, month) => (day, month),
        };
        if let Some(year) = year {
            return Date::new(year, month, day).ok();
        }
        // The last such day before the statement was made.
        let made = made?;
        [made.year(), made.year() - 1]
            .into_iter()
            .filter_map(|year| Date::new(year, month, day).ok())
            .find(|date| *date <= made)
    }
}

/// Reads a day with or without the time after it. Workbooks count days in numbers.
fn day(text: &str) -> Option<Day> {
    let text = pattern!(r"(?:T|\s+|\s*\|\s*)\d{1,2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:\s*[AaPp][Mm])?$")
        .replace(text, "");
    if let Some(date) = parse_date(&text).or_else(|| serial_day(&text)) {
        return Some(Day::Whole(date));
    }
    pattern!(r"^\d{1,2}[ -][A-Za-z]{3}$").find(&text)?;
    // Any leap year does.
    let date = parse_date(&format!("{} 2024", text.replace('-', " ")))?;
    Some(Day::WithoutYear(date.day(), date.month()))
}

impl Table {
    /// Adds the rows of one page, which no heading interrupts.
    fn add(&mut self, rows: &[Row], made: Option<Date>) -> Result<(), FileError> {
        let owners = owners(rows);
        for (index, row) in rows.iter().enumerate() {
            if row.day.is_none() {
                continue;
            }
            let of_entry: Vec<&Row> = rows
                .iter()
                .zip(&owners)
                .filter(|(_, owner)| **owner == Some(index))
                .map(|(row, _)| row)
                .collect();
            let amounts: Vec<(Kind, Money)> = of_entry
                .iter()
                .flat_map(|row| row.amounts.iter().copied())
                .collect();
            let (kind, money) = match amounts[..] {
                [] => continue,
                [amount] => amount,
                // A transaction has one amount, so the lines were taken apart wrongly.
                _ => return Err(FileError::Contradiction),
            };
            let year = of_entry.iter().find_map(|row| row.year);
            let date = row.date(year, made).ok_or(FileError::Contradiction)?;
            let mark = of_entry.iter().find_map(|row| row.mark);
            let is_plain = money.amount > 0 && money.mark.is_none();
            let change = match kind {
                Kind::Debit if is_plain => Some(-money.amount),
                Kind::Credit if is_plain => Some(money.amount),
                _ => money.change().or_else(|| Some(mark?.change(money.amount))),
            };
            let words = |texts: fn(&Row) -> &Vec<String>| {
                let texts: Vec<&str> = of_entry
                    .iter()
                    .flat_map(|row| texts(row).iter().map(String::as_str))
                    .collect();
                texts
                    .join(" ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            self.entries.push(Entry {
                date,
                description: words(|row| &row.description),
                reference: Some(words(|row| &row.reference)).filter(|text| !text.is_empty()),
                amount: money.amount,
                change,
                balance: of_entry.iter().rev().find_map(|row| row.balance),
            });
        }
        Ok(())
    }
}

/// The row with the date that each row belongs to. The gaps between the lines tell when they are
/// wider between two transactions than inside one.
fn owners(rows: &[Row]) -> Vec<Option<usize>> {
    let gaps: Vec<f64> = rows
        .windows(2)
        .map(|pair| pair[1].top - pair[0].top)
        .collect();
    let mut limits = gaps.clone();
    limits.sort_by(f64::total_cmp);
    limits.dedup();
    limits
        .into_iter()
        .find_map(|limit| owners_by_gap(rows, &gaps, limit))
        .unwrap_or_else(|| owners_in_order(rows))
}

/// Takes lines apart where the gap is wider than `limit`. `None` unless that leaves one date in
/// each block. A footer or a heading of the page can stand at either end.
fn owners_by_gap(rows: &[Row], gaps: &[f64], limit: f64) -> Option<Vec<Option<usize>>> {
    let mut owners = Vec::new();
    let mut start = 0;
    let mut blocks = Vec::new();
    for end in 1..=rows.len() {
        // Baselines of one line can differ by a little.
        if end < rows.len() && gaps[end - 1] <= limit * 1.05 {
            continue;
        }
        let mut dated = (start..end).filter(|index| rows[*index].day.is_some());
        let owner = dated.next();
        if dated.next().is_some() {
            return None;
        }
        blocks.push((owner, end - start));
        owners.extend(std::iter::repeat_n(owner, end - start));
        start = end;
    }
    let first = blocks.iter().position(|(owner, _)| owner.is_some())?;
    let last = blocks.iter().rposition(|(owner, _)| owner.is_some())?;
    let inner = &blocks[first..=last];
    let is_whole = inner.iter().all(|(owner, _)| owner.is_some());
    let is_proof = inner.iter().any(|(_, count)| *count > 1) || blocks.len() == inner.len();
    (is_whole && is_proof).then_some(owners)
}

/// Lines at equal distances follow their date. When the first line of the table has none, the
/// date is in the middle of its lines and the nearest one counts.
fn owners_in_order(rows: &[Row]) -> Vec<Option<usize>> {
    let is_centered = rows
        .first()
        .is_some_and(|row| row.day.is_none() && !row.is_stray && !row.description.is_empty());
    let dated: Vec<usize> = (0..rows.len())
        .filter(|index| rows[*index].day.is_some())
        .collect();
    let mut is_open = true;
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            if row.day.is_some() {
                is_open = true;
                return Some(index);
            }
            is_open &= !row.is_stray;
            let distance = |other: &&usize| (rows[**other].top - row.top).abs();
            let nearest = dated
                .iter()
                .filter(|_| is_centered)
                .min_by(|left, right| distance(left).total_cmp(&distance(right)));
            let above = dated.iter().rev().find(|dated| **dated < index);
            nearest.or(above).copied().filter(|_| is_open)
        })
        .collect()
}
