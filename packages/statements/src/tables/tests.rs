//! Reads made-up statements that are laid out like those of the banks. Monospace text stands for a
//! page of a PDF.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use crate::banks::Parsed;
use crate::error::FileError;
use crate::grid::{Line, page};
use crate::tables::{account, card};
use crate::workbook::Sheet;

fn pages(path: &Path) -> Vec<Vec<Line>> {
    if path.extension().is_some_and(|extension| extension == "txt") {
        vec![page(&fs::read_to_string(path).expect("a file"))]
    } else {
        let content = fs::read(path).expect("a file");
        vec![Sheet::open(&content, &[]).expect("cells").lines()]
    }
}

/// Every fixture with what it says, in the form of `expected.txt`.
fn read(folder: &str, parse: impl Fn(&[Vec<Line>]) -> Result<Parsed, FileError>) -> String {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .expect("a folder")
        .map(|entry| entry.expect("a file").path())
        .filter(|path| !path.ends_with("expected.txt"))
        .collect();
    paths.sort();
    let mut text = String::new();
    for path in paths {
        let name = path.file_name().expect("a name").display();
        let parsed = parse(&pages(&path)).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let period = parsed.period.map(|period| period.to_string());
        let _ = writeln!(
            text,
            "{name}: {} from {} to {}, {} to {}",
            period.unwrap_or_default(),
            show(parsed.span.from),
            show(parsed.span.to),
            show(parsed.opening),
            show(parsed.closing),
        );
        for row in parsed.rows {
            let (day, change) = (row.date, row.change);
            let reference = row.ref_no.map(|text| format!(" [{text}]"));
            let reference = reference.unwrap_or_default();
            let _ = writeln!(text, "  {day} {change:+} {}{reference}", row.description);
        }
    }
    text
}

fn show(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "?".to_owned(), |value| value.to_string())
}

fn compare(folder: &str, parse: impl Fn(&[Vec<Line>]) -> Result<Parsed, FileError>) {
    let folder = format!(
        "{}/tests/fixtures/tables/{folder}",
        env!("CARGO_MANIFEST_DIR")
    );
    let expected = fs::read_to_string(format!("{folder}/expected.txt")).expect("expected.txt");
    let actual = read(&folder, parse);
    assert_eq!(actual, expected, "\n{actual}");
}

#[test]
fn reads_the_statements_of_accounts() {
    compare("accounts", account);
}

#[test]
fn reads_the_statements_of_cards() {
    compare("cards", |pages| card(pages, false));
}

/// The page as a PDF that places every word on its own, as the PDFs of banks do.
fn pdf(lines: &[Line]) -> Vec<u8> {
    let mut content = String::from("BT /F1 10 Tf\n");
    for line in lines {
        for piece in &line.pieces {
            let text = piece.text.replace('(', "\\(").replace(')', "\\)");
            let (x, y) = (20.0 + piece.start * 6.0, 780.0 - line.top * 12.0);
            let _ = writeln!(content, "1 0 0 1 {x} {y} Tm ({text}) Tj");
        }
    }
    content.push_str("ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1000 800] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Courier >> >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut file = String::from("%PDF-1.4\n");
    let mut places = Vec::new();
    for (number, object) in (1..).zip(objects) {
        places.push(file.len());
        let _ = write!(file, "{number} 0 obj\n{object}\nendobj\n");
    }
    let start = file.len();
    file.push_str("xref\n0 5\n0000000000 65535 f \n");
    for place in places {
        let _ = writeln!(file, "{place:010} 00000 n ");
    }
    let _ = write!(
        file,
        "trailer << /Size 5 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    );
    file.into_bytes()
}

#[test]
fn finds_the_same_columns_in_a_pdf() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/tables/accounts"
    );
    for name in [
        "hdfc.txt",
        "icici-pdf.txt",
        "sbi-net-banking.txt",
        "axis.txt",
    ] {
        let page = pages(&Path::new(folder).join(name));
        let printed = crate::pdf::pages(&pdf(&page[0]), &[]).expect("a PDF");
        assert_eq!(account(&printed), account(&page), "{name}");
    }
}

const HEADING: &str = "Date        Details      Debit     Credit    Balance\n";

fn account_of(rows: &str) -> Result<Parsed, FileError> {
    account(&[page(&format!("{HEADING}{rows}"))])
}

#[test]
fn refuses_rows_that_do_not_add_up() {
    for rows in [
        // A row is missing.
        "01/05/2024  SHOP         10.00               90.00
02/05/2024  SHOP         10.00               70.00",
        // The amount stands in the wrong column.
        "01/05/2024  SHOP         10.00               90.00
02/05/2024  SHOP                   10.00     80.00",
        // Two amounts for one date.
        "01/05/2024  SHOP         10.00               90.00
            ANOTHER      10.00               80.00",
        // The last row is missing.
        "01/05/2024  SHOP         10.00               90.00
            CLOSING BALANCE                  80.00",
        // The balance before is another one.
        "            OPENING BALANCE                  50.00
01/05/2024  SHOP         10.00               90.00",
    ] {
        assert_eq!(account_of(rows), Err(FileError::Contradiction), "{rows}");
    }
}

#[test]
fn reads_a_statement_without_transactions() {
    let parsed =
        account_of("            OPENING BALANCE                  50.00").expect("readable");
    assert_eq!((parsed.opening, parsed.closing), (Some(5000), Some(5000)));
    assert_eq!(parsed.rows, []);
    let other = account(&[page("Dear Customer,\nyour fixed deposit 10.00")]);
    assert_eq!(other, Ok(Parsed::default()));
}

#[test]
fn goes_on_after_a_page_without_headings() {
    let first = page(&format!(
        "{HEADING}01/05/2024  SHOP         10.00               90.00"
    ));
    let second = page("Page 2\n02/05/2024  SHOP TWO     10.00               80.00");
    let parsed = account(&[first, second]).expect("readable");
    let descriptions: Vec<_> = parsed.rows.iter().map(|row| &*row.description).collect();
    assert_eq!(descriptions, ["SHOP", "SHOP TWO"]);
}

#[test]
fn names_the_period_after_the_days_covered() {
    let period = |days: &str| {
        let rows = "02/05/2024  SHOP         10.00               90.00";
        let text = format!("Statement from {days}\n{HEADING}{rows}");
        let parsed = account(&[page(&text)]).expect("readable");
        parsed.period.map(|period| period.to_string())
    };
    for (days, expected) in [
        ("01/05/2024 to 31/05/2024", Some("2024-05")),
        ("25/04/2024 to 24/05/2024", Some("2024-05")),
        ("01/04/2024 to 31/03/2025", Some("FY24-2025")),
        ("01/01/2024 to 31/12/2024", Some("2024")),
        ("01/04/2024 to 30/06/2024", None),
        ("01/04/2020 to 30/06/2024", None),
    ] {
        assert_eq!(period(days).as_deref(), expected, "{days}");
    }
}
