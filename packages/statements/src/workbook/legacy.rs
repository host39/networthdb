//! Checks the legacy Excel workbook stream before the reader copies shared strings into cells.

use std::io::{Cursor, Read};

use cfb::CompoundFile;

use crate::error::FileError;
use crate::workbook::{MAX_CELL_BYTES, MAX_FILLED_CELLS};

const MAX_STREAM_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RECORDS: usize = 500_000;
const BEGIN: u16 = 0x0809;
const END: u16 = 0x000a;
const CONTINUE: u16 = 0x003c;
const PASSWORD: u16 = 0x002f;
const SHEET: u16 = 0x0085;
const SHARED_STRINGS: u16 = 0x00fc;
const SHARED_CELL: u16 = 0x00fd;

pub fn check(content: &[u8], mut bytes: usize) -> Result<(), FileError> {
    let mut compound = CompoundFile::open(Cursor::new(content)).map_err(|_| FileError::Broken)?;
    let name = if compound.is_stream("Workbook") {
        "Workbook"
    } else {
        "Book"
    };
    let stream = compound.open_stream(name).map_err(|_| FileError::Broken)?;
    let mut workbook = Vec::new();
    stream
        .take(MAX_STREAM_BYTES + 1)
        .read_to_end(&mut workbook)
        .map_err(|_| FileError::Broken)?;
    if workbook.len() as u64 > MAX_STREAM_BYTES {
        return Err(FileError::Broken);
    }

    let mut records = MAX_RECORDS;
    let mut global = workbook.as_slice();
    let mut sheets = Vec::new();
    let mut sizes = Vec::new();
    while let Some((kind, data)) = record(&mut global, &mut records)? {
        match kind {
            SHEET => sheets
                .push(u32::from_le_bytes(*data.first_chunk().ok_or(FileError::Broken)?) as usize),
            SHARED_STRINGS => {
                let mut chunks = vec![data.get(8..).ok_or(FileError::Broken)?];
                while global.starts_with(&CONTINUE.to_le_bytes()) {
                    let (_, next) = record(&mut global, &mut records)?.ok_or(FileError::Broken)?;
                    chunks.push(next);
                }
                sizes = string_sizes(&chunks, MAX_CELL_BYTES)?;
            }
            PASSWORD if u16::from_le_bytes(*data.first_chunk().ok_or(FileError::Broken)?) != 0 => {
                return Err(FileError::Password);
            }
            END => break,
            _ => {}
        }
    }

    for offset in sheets {
        let mut sheet = workbook.get(offset..).ok_or(FileError::Broken)?;
        let mut began = false;
        let mut nested = 0;
        while let Some((kind, data)) = record(&mut sheet, &mut records)? {
            match kind {
                BEGIN if began => nested += 1,
                BEGIN => began = true,
                END if nested > 0 => nested -= 1,
                END => break,
                SHARED_CELL if nested == 0 => {
                    let index = data.get(6..).ok_or(FileError::Broken)?;
                    let index =
                        u32::from_le_bytes(*index.first_chunk().ok_or(FileError::Broken)?) as usize;
                    if let Some(size) = sizes.get(index) {
                        bytes = bytes.checked_sub(*size).ok_or(FileError::Broken)?;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn record<'a>(
    tail: &mut &'a [u8],
    records: &mut usize,
) -> Result<Option<(u16, &'a [u8])>, FileError> {
    if tail.is_empty() {
        return Ok(None);
    }
    *records = records.checked_sub(1).ok_or(FileError::Broken)?;
    let ([tag_lo, tag_hi, len_lo, len_hi], rest) =
        tail.split_first_chunk().ok_or(FileError::Broken)?;
    let kind = u16::from_le_bytes([*tag_lo, *tag_hi]);
    let length = usize::from(u16::from_le_bytes([*len_lo, *len_hi]));
    let (data, rest) = rest.split_at_checked(length).ok_or(FileError::Broken)?;
    *tail = rest;
    Ok(Some((kind, data)))
}

/// Count an upper bound on the UTF-8 bytes for each entry without decoding the strings.
fn string_sizes(chunks: &[&[u8]], mut bytes: usize) -> Result<Vec<usize>, FileError> {
    let mut sizes = Vec::new();
    let mut table = StringTable { chunks, rest: &[] };
    while table.advance() {
        if sizes.len() == MAX_FILLED_CELLS {
            return Err(FileError::Broken);
        }
        let [lo, hi, flags] = table.take()?;
        let characters = usize::from(u16::from_le_bytes([lo, hi]));
        let size = characters * 4;
        bytes = bytes.checked_sub(size).ok_or(FileError::Broken)?;
        let formatting = if flags & 8 == 0 {
            0
        } else {
            usize::from(u16::from_le_bytes(table.take()?)) * 4
        };
        let extension = if flags & 4 == 0 {
            0
        } else {
            u32::from_le_bytes(table.take()?) as usize
        };
        table.characters(characters, flags & 1 != 0)?;
        table.skip(formatting)?;
        table.skip(extension)?;
        sizes.push(size);
    }
    Ok(sizes)
}

struct StringTable<'a> {
    chunks: &'a [&'a [u8]],
    rest: &'a [u8],
}

impl StringTable<'_> {
    fn advance(&mut self) -> bool {
        while self.rest.is_empty() {
            let Some((chunk, remaining)) = self.chunks.split_first() else {
                return false;
            };
            self.rest = chunk;
            self.chunks = remaining;
        }
        true
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], FileError> {
        let (bytes, rest) = self.rest.split_first_chunk().ok_or(FileError::Broken)?;
        self.rest = rest;
        Ok(*bytes)
    }

    fn skip(&mut self, mut bytes: usize) -> Result<(), FileError> {
        while bytes > 0 {
            if !self.advance() {
                return Err(FileError::Broken);
            }
            let consumed = bytes.min(self.rest.len());
            self.rest = &self.rest[consumed..];
            bytes -= consumed;
        }
        Ok(())
    }

    fn characters(&mut self, mut characters: usize, mut wide: bool) -> Result<(), FileError> {
        while characters > 0 {
            let width = if wide { 2 } else { 1 };
            let taken = characters.min(self.rest.len() / width);
            self.rest = &self.rest[taken * width..];
            characters -= taken;
            if characters > 0 {
                // A continued string starts its next record with the encoding flag.
                self.rest = &[];
                if !self.advance() {
                    return Err(FileError::Broken);
                }
                let [flags] = self.take()?;
                wide = flags & 1 != 0;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_legacy_workbook_past_its_expanded_text_budget() {
        let statement = include_bytes!("../../tests/fixtures/files/icici.xls");
        assert!(check(statement, MAX_CELL_BYTES).is_ok());
        assert_eq!(check(statement, 10), Err(FileError::Broken));
    }
}
