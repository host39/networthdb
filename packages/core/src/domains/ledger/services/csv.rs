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
    csv_records(text).first().is_some_and(|header| {
        HEADER.iter().enumerate().all(|(index, name)| {
            header
                .get(index)
                .is_some_and(|cell| cell.trim().eq_ignore_ascii_case(name))
        })
    })
}

/// The rows that move money. A row without a date or a description is skipped.
pub fn parse_transactions(text: &str) -> DomainResult<Vec<CsvRow>> {
    let mut rows = Vec::new();
    for (index, record) in csv_records(text).iter().enumerate().skip(1) {
        let cell = |column: usize| record.get(column).map_or("", |cell| cell.trim());
        let (date, description) = (cell(0), cell(1));
        if date.is_empty() || description.is_empty() {
            continue;
        }
        let invalid =
            |message: &str| DomainError::validation(message).with_context("row", index + 1);
        let amount = |column: usize| {
            parse_amount(cell(column)).map_err(|_| invalid("Amount is not a number."))
        };
        let debit = amount(4)?;
        let change = if debit > 0 { -debit } else { amount(3)?.max(0) };
        if change == 0 {
            continue;
        }
        rows.push(CsvRow {
            date: date.parse().map_err(|_| invalid("Date is invalid."))?,
            description: description.to_owned(),
            ref_no: Some(cell(2))
                .filter(|text| !text.is_empty())
                .map(str::to_owned),
            change,
        });
    }
    Ok(rows)
}

/// The rows of a CSV file that are not blank.
pub fn csv_records(text: &str) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = vec![String::new()];
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                push(&mut record, '"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => record.push(String::new()),
            '\n' if !quoted => finish(&mut records, &mut record),
            _ => push(&mut record, char),
        }
    }
    finish(&mut records, &mut record);
    records
}

fn push(record: &mut [String], char: char) {
    if let Some(cell) = record.last_mut() {
        cell.push(char);
    }
}

fn finish(records: &mut Vec<Vec<String>>, record: &mut Vec<String>) {
    let done = std::mem::replace(record, vec![String::new()]);
    if done.iter().any(|cell| !cell.trim().is_empty()) {
        records.push(done);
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
            ,No date,,1.00,,\n\n";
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
        ] {
            let error = parse_transactions(&format!("{header}{row}")).expect_err(row);
            assert_eq!(error.to_string(), message);
            assert_eq!(error.context()["row"], 2);
        }
    }

    #[test]
    fn knows_other_files() {
        assert!(!is_transactions_csv("Txn Date,Narration\n1,2"));
        assert!(!is_transactions_csv(""));
    }
}
