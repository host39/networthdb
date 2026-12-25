//! Files with cells: Excel workbooks, with or without a password, and text with separators.

mod encryption;
mod legacy;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Cursor;

use calamine::{Data, Reader, Xls, XlsError, XlsOptions};
use networthdb_core::domains::ledger::services::csv_records;

use crate::archive;
use crate::error::{FileError, with_passwords};
use crate::grid::{Line, Piece};
use crate::text::pattern;

/// How the formats before 2007 and all workbooks with a password start.
const COMPOUND_FILE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
/// What sets cells apart in a text without commas for it. Descriptions can have commas too.
const SEPARATORS: [&str; 2] = [WIDE_SEPARATOR, "\t"];
pub const WIDE_SEPARATOR: &str = "~|~";
const MAX_FILLED_CELLS: usize = 200_000;
const MAX_CELL_BYTES: usize = 16 * 1024 * 1024;
const MAX_LEGACY_RANGE_CELLS: usize = 500_000;

struct CellBudget {
    cells: usize,
    bytes: usize,
}

impl Default for CellBudget {
    fn default() -> Self {
        Self {
            cells: MAX_FILLED_CELLS,
            bytes: MAX_CELL_BYTES,
        }
    }
}

impl CellBudget {
    fn count(&mut self, bytes: usize) -> Result<(), FileError> {
        self.cells = self.cells.checked_sub(1).ok_or(FileError::Broken)?;
        self.bytes = self.bytes.checked_sub(bytes).ok_or(FileError::Broken)?;
        Ok(())
    }
}

/// The filled cells of a row by their column.
pub type Row = BTreeMap<u32, String>;

/// The first sheet of a workbook.
#[derive(Default)]
pub struct Sheet {
    /// The names of all sheets.
    pub names: Vec<String>,
    rows: BTreeMap<u32, Row>,
}

impl Sheet {
    pub fn open(content: &[u8], passwords: &[String]) -> Result<Self, FileError> {
        if encryption::is_encrypted(content) {
            let content =
                with_passwords(passwords, |password| encryption::decrypt(content, password))?;
            Self::read(&content, CellBudget::default())
        } else if content.starts_with(b"PK") {
            Self::read(content, CellBudget::default())
        } else if content.starts_with(&COMPOUND_FILE) {
            Self::read_xls(content)
        } else {
            // Some banks name a text file `.xls`.
            let text = std::str::from_utf8(content).map_err(|_| FileError::Broken)?;
            if text.starts_with("%PDF") || !text.contains(['\t', ',']) {
                return Err(FileError::Broken);
            }
            Self::from_text(text)
        }
    }

    /// Reads text whose cells are set apart by tabs, commas or `~|~`.
    pub fn from_text(text: &str) -> Result<Self, FileError> {
        let separator = SEPARATORS
            .into_iter()
            .find(|separator| text.contains(separator));
        let records = match separator {
            Some(separator) => text
                .lines()
                .map(|line| line.split(separator).map(str::to_owned).collect())
                .collect(),
            None => csv_records(text).map_err(FileError::Csv)?,
        };
        let mut sheet = Self::default();
        for (row, cells) in (1..).zip(records) {
            for (column, cell) in (1..).zip(cells) {
                // Written as a formula, a long number keeps its digits.
                let cell = cell.trim().trim_start_matches('=').trim_matches('"').trim();
                sheet.set(row, column, cell);
            }
        }
        Ok(sheet)
    }

    /// The format before 2007.
    fn read_xls(content: &[u8]) -> Result<Self, FileError> {
        legacy::check(content, MAX_CELL_BYTES)?;
        let mut options = XlsOptions::default();
        options.max_cells = MAX_LEGACY_RANGE_CELLS;
        let mut book: Xls<_> =
            Xls::new_with_options(Cursor::new(content), options).map_err(|error| match error {
                XlsError::Password => FileError::Password,
                _ => FileError::Broken,
            })?;
        let mut sheet = Self {
            names: book.sheet_names(),
            ..Self::default()
        };
        let range = book.worksheet_range_at(0).ok_or(FileError::Broken)?;
        let range = range.map_err(|_| FileError::Broken)?;
        let (top, left) = range.start().unwrap_or_default();
        let mut budget = CellBudget::default();
        for (row, column, cell) in range.used_cells() {
            let (Ok(row), Ok(column)) = (u32::try_from(row), u32::try_from(column)) else {
                continue;
            };
            let text = match cell {
                Data::String(text) => Cow::Borrowed(text.as_str()),
                Data::DateTime(day) => Cow::Owned(day.as_f64().to_string()),
                cell => Cow::Owned(cell.to_string()),
            };
            let text = text.trim();
            if !text.is_empty() {
                budget.count(text.len())?;
                sheet.set(top + row + 1, left + column + 1, text);
            }
        }
        Ok(sheet)
    }

    fn set(&mut self, row: u32, column: u32, cell: &str) {
        if !cell.is_empty() {
            let row = self.rows.entry(row).or_default();
            row.insert(column, cell.to_owned());
        }
    }

    /// The rows as lines, each cell in the middle of its column.
    pub fn lines(&self) -> Vec<Line> {
        let piece = |(column, cell): (&u32, &String)| Piece {
            start: f64::from(*column),
            end: f64::from(*column) + 0.5,
            text: rounded(cell).unwrap_or_else(|| cell.clone()),
        };
        self.rows
            .iter()
            .map(|(row, cells)| Line {
                top: f64::from(*row),
                pieces: cells.iter().map(piece).collect(),
            })
            .collect()
    }

    fn read(content: &[u8], budget: CellBudget) -> Result<Self, FileError> {
        let mut archive = archive::open(content)?;
        let names = archive::names(&archive);
        let has_shared_strings = names.iter().any(|name| name == "xl/sharedStrings.xml");
        let first = names
            .into_iter()
            .filter(|name| pattern!(r"^xl/worksheets/sheet\d+\.xml$").is_match(name))
            .min_by_key(|name| (name.len(), name.clone()))
            .ok_or(FileError::Broken)?;
        let mut file = |path: &str| {
            archive::read(&mut archive, path, "")
                .map(|content| String::from_utf8_lossy(&content).into_owned())
        };
        let strings = if has_shared_strings {
            shared_strings(&file("xl/sharedStrings.xml")?)?
        } else {
            Vec::new()
        };
        Ok(Self {
            names: pattern!(r#"<(?:\w+:)?sheet\b[^>]*\bname="([^"]+)""#)
                .captures_iter(&file("xl/workbook.xml")?)
                .map(|name| unescape(&name[1]))
                .collect(),
            rows: rows(&file(&first)?, &strings, budget)?,
        })
    }

    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.rows.values()
    }

    /// The amount below the cell with this label, else the next cell of its row.
    pub fn value(&self, label: &str) -> String {
        let found = self.rows.iter().find_map(|(row, cells)| {
            let mut cells_in_order = cells.iter();
            let (column, _) = cells_in_order.find(|(_, cell)| cell.eq_ignore_ascii_case(label))?;
            Some((*row, *column, cells))
        });
        let Some((row, column, cells)) = found else {
            return String::new();
        };
        let below = self
            .rows
            .get(&(row + 1))
            .and_then(|cells| cells.get(&column));
        let mut beside = cells.range(column + 1..).map(|(_, cell)| cell);
        below
            .filter(|cell| cell.replace(',', "").parse::<f64>().is_ok())
            .or_else(|| beside.find(|cell| !cell.eq_ignore_ascii_case(label)))
            .or(below)
            .cloned()
            .unwrap_or_default()
    }
}

/// Workbooks store `0.3` as `0.30000000000000004` and `1E-2`.
fn rounded(cell: &str) -> Option<String> {
    pattern!(r"^-?\d+(?:\.\d{3,}(?:E[+-]?\d+)?|(?:\.\d+)?E[+-]?\d+)$").find(cell)?;
    let number: f64 = cell.parse().ok()?;
    Some(format!("{number:.2}"))
}

fn shared_strings(xml: &str) -> Result<Vec<String>, FileError> {
    let mut budget = CellBudget::default();
    pattern!(r"(?s)<(?:\w+:)?si\b[^>]*>(.*?)</(?:\w+:)?si>")
        .captures_iter(xml)
        .map(|item| {
            let text = texts(&item[1]);
            budget.count(text.len())?;
            Ok(text)
        })
        .collect()
}

/// The text of a cell, which can come in parts with a format each.
fn texts(xml: &str) -> String {
    pattern!(r"(?s)<(?:\w+:)?t(?:\s[^>]*)?>(.*?)</(?:\w+:)?t>")
        .captures_iter(xml)
        .map(|text| unescape(&text[1]))
        .collect()
}

fn rows(
    xml: &str,
    strings: &[String],
    mut budget: CellBudget,
) -> Result<BTreeMap<u32, Row>, FileError> {
    let mut rows: BTreeMap<u32, Row> = BTreeMap::new();
    let cells = pattern!(r"(?s)<(?:\w+:)?c\b([^>]*?)(?:/>|>(.*?)</(?:\w+:)?c>)");
    for cell in cells.captures_iter(xml) {
        let Some(place) = pattern!(r#"\br="([A-Z]{1,3})(\d{1,7})""#).captures(&cell[1]) else {
            continue;
        };
        let column = place[1].bytes().fold(0, |column, letter| {
            column * 26 + u32::from(letter - b'A') + 1
        });
        let content = cell.get(2).map_or("", |content| content.as_str());
        let raw = pattern!(r"(?s)<(?:\w+:)?v(?:\s[^>]*)?>(.*?)</(?:\w+:)?v>").captures(content);
        let raw = raw.map(|raw| unescape(&raw[1])).unwrap_or_default();
        let value = if cell[1].contains(r#"t="inlineStr""#) {
            Cow::Owned(texts(content))
        } else if cell[1].contains(r#"t="s""#) {
            let string = raw.parse().ok().and_then(|index: usize| strings.get(index));
            Cow::Borrowed(string.map_or("", String::as_str))
        } else {
            Cow::Owned(raw)
        };
        let value = value.trim();
        if let Ok(row) = place[2].parse()
            && !value.is_empty()
        {
            budget.count(value.len())?;
            rows.entry(row)
                .or_default()
                .insert(column, value.to_owned());
        }
    }
    Ok(rows)
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_workbook_past_its_cell_text_budget() {
        let statement = include_bytes!("../tests/fixtures/files/bob.xlsx");
        let statement = encryption::decrypt(statement, "example").expect("ordinary workbook");
        assert!(Sheet::read(&statement, CellBudget::default()).is_ok());
        let budget = CellBudget {
            cells: MAX_FILLED_CELLS,
            bytes: 10,
        };
        assert!(matches!(
            Sheet::read(&statement, budget),
            Err(FileError::Broken)
        ));
    }
}
