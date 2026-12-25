//! The transaction file format: `Date,Description,Ref,Credited,Debited`, further columns ignored.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domains::ledger::entities::TransactionInput;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::parse_amount;

const HEADER: [&str; 5] = ["date", "description", "ref", "credited", "debited"];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CsvRow {
    pub date: Date,
    pub description: String,
    pub ref_no: Option<String>,
    /// Minor units: above zero for money in, below zero for money out.
    pub change: i64,
}

impl CsvRow {
    /// What the row says about `account`, with `other` on the other side.
    pub fn into_input(self, account: Uuid, other: Uuid) -> TransactionInput {
        let (source, destination) = if self.change < 0 {
            (account, other)
        } else {
            (other, account)
        };
        TransactionInput {
            date: self.date,
            amount: self.change.saturating_abs(),
            source_account_id: source,
            destination_account_id: destination,
            description: self.description,
            ref_no: self.ref_no,
            category_id: None,
            subcategory_id: None,
            tag_ids: Vec::new(),
        }
    }
}

pub fn is_transactions_csv(text: &str) -> bool {
    CsvRecords::new(text).next().is_some_and(|record| {
        record.is_ok_and(|(_, header)| {
            HEADER.iter().enumerate().all(|(index, name)| {
                header
                    .get(index)
                    .is_some_and(|cell| cell.trim().eq_ignore_ascii_case(name))
            })
        })
    })
}

/// The rows that move money. Blank rows and rows with no movement are ignored.
pub fn parse_transactions(text: &str) -> DomainResult<Vec<CsvRow>> {
    let mut rows = Vec::new();
    let invalid_quotes = |row| row_error(row, "CSV quoting is invalid.");
    let mut records = CsvRecords::new(text);
    records.next().transpose().map_err(invalid_quotes)?;
    for record in records {
        let (row, record) = record.map_err(invalid_quotes)?;
        let invalid = |message| row_error(row, message);
        if record.len() < HEADER.len() {
            return Err(invalid("Some columns are missing."));
        }
        let cell = |column: usize| record[column].trim();
        let date = cell(0).parse().map_err(|_| invalid("Date is invalid."))?;
        let description = cell(1);
        if description.is_empty() {
            return Err(invalid("Description is missing."));
        }
        let amount = |column: usize| {
            let text = cell(column);
            let amount = parse_amount(text).map_err(|_| invalid("Amount is not a number."))?;
            if amount < 0 || text.starts_with('-') {
                return Err(invalid("Credit and debit amounts must be non-negative."));
            }
            Ok(amount)
        };
        let credit = amount(3)?;
        let debit = amount(4)?;
        if credit > 0 && debit > 0 {
            return Err(invalid("A row cannot have both a credit and a debit."));
        }
        let change = credit - debit;
        if change == 0 {
            continue;
        }
        rows.push(CsvRow {
            date,
            description: description.to_owned(),
            ref_no: Some(cell(2))
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
            change,
        });
    }
    Ok(rows)
}

fn row_error(row: usize, message: &str) -> DomainError {
    DomainError::validation(format!("Row {row}: {message}")).with_context("row", row)
}

/// The nonblank records, or the starting line of the first incorrectly quoted record.
pub fn csv_records(text: &str) -> Result<Vec<Vec<String>>, usize> {
    CsvRecords::new(text)
        .map(|record| record.map(|(_, cells)| cells))
        .collect()
}

#[derive(Clone, Copy)]
enum CellState {
    Start,
    Unquoted,
    Quoted,
    Closed,
}

struct CsvRecords<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
}

impl<'a> CsvRecords<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.trim_start_matches('\u{feff}').chars().peekable(),
            line: 1,
        }
    }

    fn record(&mut self, start: usize) -> Result<Vec<String>, usize> {
        use CellState::{Closed, Quoted, Start, Unquoted};

        let mut cells = Vec::new();
        let mut cell = String::new();
        let mut state = Start;
        while let Some(char) = self.chars.next() {
            match (state, char) {
                (Start, '"') => state = Quoted,
                (Quoted, '"') if self.chars.next_if_eq(&'"').is_some() => cell.push('"'),
                (Quoted, '"') => state = Closed,
                (Unquoted | Closed, '"') => return Err(start),
                (Quoted, '\r' | '\n') => {
                    self.line += 1;
                    cell.push(char);
                    if char == '\r' && self.chars.next_if_eq(&'\n').is_some() {
                        cell.push('\n');
                    }
                }
                (_, '\r' | '\n') => {
                    self.line += 1;
                    if char == '\r' {
                        self.chars.next_if_eq(&'\n');
                    }
                    break;
                }
                (Quoted, _) => cell.push(char),
                (_, ',') => {
                    cells.push(std::mem::take(&mut cell));
                    state = Start;
                }
                (Closed, _) => return Err(start),
                _ => {
                    cell.push(char);
                    state = Unquoted;
                }
            }
        }
        if matches!(state, Quoted) {
            return Err(start);
        }
        cells.push(cell);
        Ok(cells)
    }
}

impl Iterator for CsvRecords<'_> {
    type Item = Result<(usize, Vec<String>), usize>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.chars.peek().is_some() {
            let start = self.line;
            match self.record(start) {
                Ok(cells) if cells.iter().all(|cell| cell.trim().is_empty()) => {}
                result => return Some(result.map(|cells| (start, cells))),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn reads_the_files_of_the_node_app() {
        let text = "Date,Description,Ref,Credited,Debited,File\n\
            2024-01-15,Coffee shop,,0.00,10.00,a.pdf\n\
            2024-01-16,\"Salary, \"\"June\"\"\",R1,\"1,500.50\",0.00,a.pdf\r\n\
            2024-01-17,Nothing moved,,0.00,0.00,a.pdf\n\
            \n";
        assert!(is_transactions_csv(text));
        assert_eq!(
            parse_transactions(text).expect("valid"),
            [
                CsvRow {
                    date: date(2024, 1, 15),
                    description: "Coffee shop".to_owned(),
                    ref_no: None,
                    change: -1000,
                },
                CsvRow {
                    date: date(2024, 1, 16),
                    description: "Salary, \"June\"".to_owned(),
                    ref_no: Some("R1".to_owned()),
                    change: 150_050,
                },
            ]
        );
    }

    #[test]
    fn names_the_row_it_cannot_read() {
        let header = "date,description,ref,credited,debited\n";
        for (row, message) in [
            ("2024-13-01,Coffee,,1.00,", "Date is invalid."),
            ("2024-12-01,Coffee,,one,", "Amount is not a number."),
            (",No date,,1.00,", "Date is invalid."),
            ("2024-12-01,Coffee", "Some columns are missing."),
            ("2024-12-01,,,1.00,", "Description is missing."),
            (
                "2024-12-01,Refund,,-20.00,",
                "Credit and debit amounts must be non-negative.",
            ),
            (
                "2024-12-01,Refund,,,-20.00",
                "Credit and debit amounts must be non-negative.",
            ),
            (
                "2024-12-01,Coffee,,1.00,2.00",
                "A row cannot have both a credit and a debit.",
            ),
        ] {
            let error = parse_transactions(&format!("{header}{row}")).expect_err(row);
            assert_eq!(error.to_string(), format!("Row 2: {message}"));
            assert_eq!(error.context()["row"], 2);
        }
    }

    #[test]
    fn refuses_bad_quoting_without_losing_the_header() {
        let header = "date,description,ref,credited,debited\r\n";
        for row in [
            "2024-12-01,5\" pipe,,1.00,",
            "2024-12-01,5\" pipe,,1.00,\n2024-12-02,6\" pipe,,2.00,",
            "2024-12-01,\"Coffee\" shop,,1.00,",
            "2024-12-01,\"Coffee,,1.00,",
        ] {
            let text = format!("{header}{row}");
            assert!(is_transactions_csv(&text), "{row}");
            let error = parse_transactions(&text).expect_err(row);
            assert_eq!(error.context()["row"], 2);
            assert_eq!(error.to_string(), "Row 2: CSV quoting is invalid.");
        }
    }

    #[test]
    fn counts_physical_lines_after_multiline_records() {
        let text = "\u{feff}date,description,ref,credited,debited\r\n\
            \r\n2024-12-01,\"Coffee\r\nshop\" ,,1.00,";
        let error = parse_transactions(text).expect_err("space after closing quote");
        assert_eq!(error.context()["row"], 3);

        let valid = text.replace("shop\" ", "shop\"");
        let rows = parse_transactions(&valid).expect("quoted multiline description");
        assert_eq!(rows[0].description, "Coffee\r\nshop");

        let later_error = format!("{valid}\r\n2024-12-02,Coffee,,nonnumeric,");
        let error = parse_transactions(&later_error).expect_err("malformed amount");
        assert_eq!(error.context()["row"], 5);
    }

    #[test]
    fn knows_other_files() {
        assert!(!is_transactions_csv("Txn Date,Narration\n1,2"));
        assert!(!is_transactions_csv(""));
    }
}
