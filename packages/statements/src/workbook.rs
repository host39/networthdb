//! Excel workbooks: their cells, and how to open one with a password.

mod encryption;

use std::collections::BTreeMap;

use crate::archive;
use crate::error::{FileError, with_passwords};
use crate::text::pattern;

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
        } else {
            Self::read(content)
        }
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
