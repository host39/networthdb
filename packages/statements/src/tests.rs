use jiff::Timestamp;
use jiff::civil::date;
use networthdb_core::UserId;
use networthdb_core::domains::accounts::entities::{AccountDraft, AccountSecrets, AccountType};
use networthdb_core::domains::statements::period::Period;
use uuid::Uuid;

use super::*;

const PDF: &[u8] = include_bytes!("../tests/fixtures/files/onecard.pdf");
const WORKBOOK: &[u8] = include_bytes!("../tests/fixtures/files/bob.xlsx");

const CSV: &[u8] = include_bytes!("../tests/fixtures/tables/accounts/kotak.csv");
const OLD_WORKBOOK: &[u8] = include_bytes!("../tests/fixtures/files/icici.xls");

fn account(bank: &str, passwords: &[&str]) -> Account {
    let draft = AccountDraft {
        account_type: AccountType::CreditCard,
        bank: bank.to_owned(),
        variant: None,
        opening_date: date(2020, 1, 1),
        closing_date: None,
        secrets: AccountSecrets {
            account_number: "example".to_owned(),
            passwords: passwords.iter().map(|&text| text.to_owned()).collect(),
            ..AccountSecrets::default()
        },
    };
    Account::new(UserId::new(Uuid::now_v7()), draft, Timestamp::UNIX_EPOCH).expect("valid")
}

async fn read(
    account: &Account,
    format: FileFormat,
    annual: bool,
    content: &[u8],
) -> DomainResult<Option<StatementReading>> {
    BankStatementReader
        .read(account, format, annual, content.to_vec())
        .await
}

fn month(year: i16, month: i8) -> Option<Period> {
    Some(Period::Month(date(year, month, 1)))
}

#[test]
fn supported_banks_have_default_statement_senders() {
    for bank in BankStatementReader.banks() {
        let account = account(bank.bank, &[]);
        assert!(
            !BankStatementReader
                .mail_rules(&account)
                .from_addresses
                .is_empty(),
            "{}",
            bank.bank
        );
    }
}

#[tokio::test]
async fn reads_a_protected_pdf() {
    let account = account("OneCard", &["other", "example"]);
    let reading = read(&account, FileFormat::Pdf, false, PDF).await;
    let reading = reading.expect("opens").expect("a known bank");
    assert_eq!(reading.period, month(2021, 8));
    let range = reading.range.expect("a range");
    assert_eq!(
        (range.from, range.to),
        (date(2021, 8, 1), date(2021, 8, 31))
    );
    assert!(!reading.approximate);
    assert_eq!(reading.opening_balance, Some(-500_000));
    assert_eq!(reading.closing_balance, Some(-188_000));
    assert_eq!(reading.rows.len(), 5);
}

#[tokio::test]
async fn reads_a_protected_workbook() {
    let account = account("bob", &["example"]);
    let reading = read(&account, FileFormat::Xlsx, false, WORKBOOK).await;
    let reading = reading.expect("opens").expect("a known bank");
    assert_eq!(reading.period, month(2026, 2));
    assert_eq!(reading.opening_balance, Some(23_400));
    assert_eq!(reading.closing_balance, Some(0));
    let rows: Vec<_> = reading
        .rows
        .iter()
        .map(|row| {
            (
                row.date,
                row.description.as_str(),
                row.ref_no.as_deref(),
                row.change,
            )
        })
        .collect();
    let expected = [
        (date(2026, 2, 19), "SHOP & CAFE", Some("REF123"), -124_070),
        (date(2026, 2, 18), "BBPS-PAYMENT", None, 23_400),
    ];
    assert_eq!(rows, expected);

    let annual = read(&account, FileFormat::Xlsx, true, WORKBOOK).await;
    let annual = annual.expect("opens").expect("a known bank");
    assert_eq!(annual.period, Some(Period::FiscalYear(2027)));
}

#[tokio::test]
async fn reads_a_workbook_from_before_2007() {
    let mut account = account("icici", &[]);
    account.account_type = AccountType::Bank;
    let reading = read(&account, FileFormat::Xls, false, OLD_WORKBOOK).await;
    let reading = reading.expect("opens").expect("a statement");
    assert_eq!(reading.period, month(2024, 5));
    assert_eq!(reading.opening_balance, Some(100_000));
    assert_eq!(reading.closing_balance, Some(110_050));
    let changes: Vec<_> = reading.rows.iter().map(|row| row.change).collect();
    assert_eq!(changes, [-10_000, 20_050]);
    assert_eq!(
        BankStatementReader.mail_rules(&account),
        MailRules {
            from_addresses: vec!["icicibank.com".to_owned(), "icicibank.co.in".to_owned()],
            ..MailRules::default()
        }
    );
}

#[tokio::test]
async fn says_why_a_file_does_not_open() {
    let locked = account("onecard", &["other"]);
    let error = read(&locked, FileFormat::Pdf, false, PDF).await;
    let message = "None of the account's passwords opens this file.";
    assert_eq!(error.expect_err("locked").to_string(), message);
    let broken = account("bob", &["example"]);
    for format in [FileFormat::Pdf, FileFormat::Xlsx] {
        for content in [b"%PDF-1.7".as_slice(), &PDF[..2000], &WORKBOOK[..2000], b""] {
            let error = read(&broken, format, false, content).await;
            assert_eq!(
                error.expect_err("broken").to_string(),
                "This file could not be read."
            );
        }
    }
}

#[tokio::test]
async fn leaves_other_banks_alone() {
    let other = account("Example Bank", &[]);
    let reading = read(&other, FileFormat::Pdf, false, PDF).await;
    assert_eq!(reading.expect("no error"), None);
    // Its headings are enough for the statement of an account.
    let mut other = other;
    other.account_type = AccountType::Bank;
    let reading = read(&other, FileFormat::Csv, false, CSV).await;
    let reading = reading.expect("opens").expect("a statement");
    assert_eq!(reading.period, month(2024, 5));
    assert_eq!(reading.rows.len(), 2);
}

#[test]
fn lists_the_banks_with_their_cards() {
    let banks = BankStatementReader.banks();
    assert_eq!(banks.len(), 29);
    let yes = banks.iter().find(|bank| bank.bank == "yes");
    assert_eq!(yes.expect("listed").variants, ["default", "ace"]);
    let canara = banks.iter().find(|bank| bank.bank == "canara");
    assert_eq!(canara.expect("listed").variants, [""; 0]);
}
