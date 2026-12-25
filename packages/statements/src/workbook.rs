//! Files with cells: Excel workbooks, with or without a password, and text with separators.

mod encryption;

use std::collections::BTreeMap;
use std::io::Cursor;

use calamine::{Data, Reader, Xls, XlsError};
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
            Self::read(&content)
        } else if content.starts_with(b"PK") {
            Self::read(content)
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
        let mut book: Xls<_> = Xls::new(Cursor::new(content)).map_err(|error| match error {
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
        for (row, column, cell) in range.used_cells() {
            let (Ok(row), Ok(column)) = (u32::try_from(row), u32::try_from(column)) else {
                continue;
            };
            let text = match cell {
                Data::DateTime(day) => day.as_f64().to_string(),
                cell => cell.to_string(),
            };
            sheet.set(top + row + 1, left + column + 1, text.trim());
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

    fn read(content: &[u8]) -> Result<Self, FileError> {
        let mut archive = archive::open(content)?;
        let first = archive::names(&archive)
            .into_iter()
            .filter(|name| pattern!(r"^xl/worksheets/sheet\d+\.xml$").is_match(name))
            .min_by_key(|name| (name.len(), name.clone()))
            .ok_or(FileError::Broken)?;
        let mut file = |path: &str| {
            archive::read(&mut archive, path, "")
                .map(|content| String::from_utf8_lossy(&content).into_owned())
        };
        let strings = shared_strings(&file("xl/sharedStrings.xml").unwrap_or_default());
        Ok(Self {
            names: pattern!(r#"<(?:\w+:)?sheet\b[^>]*\bname="([^"]+)""#)
                .captures_iter(&file("xl/workbook.xml")?)
                .map(|name| unescape(&name[1]))
                .collect(),
            rows: rows(&file(&first)?, &strings),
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

fn shared_strings(xml: &str) -> Vec<String> {
    pattern!(r"(?s)<(?:\w+:)?si\b[^>]*>(.*?)</(?:\w+:)?si>")
        .captures_iter(xml)
        .map(|item| texts(&item[1]))
        .collect()
}

/// The text of a cell, which can come in parts with a format each.
fn texts(xml: &str) -> String {
    pattern!(r"(?s)<(?:\w+:)?t(?:\s[^>]*)?>(.*?)</(?:\w+:)?t>")
        .captures_iter(xml)
        .map(|text| unescape(&text[1]))
        .collect()
}

fn rows(xml: &str, strings: &[String]) -> BTreeMap<u32, Row> {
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
            texts(content)
        } else if cell[1].contains(r#"t="s""#) {
            let string = raw.parse().ok().and_then(|index: usize| strings.get(index));
            string.cloned().unwrap_or_default()
        } else {
            raw
        };
        let value = value.trim();
        if let Ok(row) = place[2].parse()
            && !value.is_empty()
        {
            rows.entry(row)
                .or_default()
                .insert(column, value.to_owned());
        }
    }
    rows
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
