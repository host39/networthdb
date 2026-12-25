#![cfg(target_os = "linux")]

use networthdb_core::domains::accounts::entities::{
    Account, AccountDraft, AccountSecrets, AccountType,
};
use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::ports::statement_reader::StatementReader;
use networthdb_core::{Clock, SystemClock, UserId};
use networthdb_statements::{BankStatementReader, enable_statement_worker};
use uuid::Uuid;

const PDF: &[u8] = include_bytes!("../../../packages/statements/tests/fixtures/files/onecard.pdf");
const ZIP: &[u8] = include_bytes!("../../../packages/statements/tests/fixtures/files/icici.zip");

#[tokio::test]
async fn server_runs_the_statements_worker() {
    enable_statement_worker(env!("CARGO_BIN_EXE_server").into());
    let account = Account::new(
        UserId::new(Uuid::now_v7()),
        AccountDraft {
            account_type: AccountType::CreditCard,
            bank: "onecard".to_owned(),
            variant: None,
            opening_date: SystemClock.today(),
            closing_date: None,
            secrets: AccountSecrets {
                account_number: "example".to_owned(),
                passwords: vec!["example".to_owned()],
                ..AccountSecrets::default()
            },
        },
        SystemClock.now(),
    )
    .expect("test account");

    let error = BankStatementReader
        .read(&account, FileFormat::Pdf, false, Vec::new())
        .await
        .expect_err("an empty file is broken");
    assert_eq!(error.to_string(), "This file could not be read.");

    let statement = BankStatementReader
        .read(&account, FileFormat::Pdf, false, PDF.to_vec())
        .await
        .expect("worker reads an ordinary protected statement")
        .expect("statement");
    assert_eq!(statement.rows.len(), 5);
    assert_eq!(statement.closing_balance, Some(-188_000));

    let files = BankStatementReader
        .unpack(&account, ZIP.to_vec())
        .await
        .expect("worker opens ZIP");
    assert!(
        files
            .iter()
            .any(|file| file.name.ends_with(".csv") && !file.content.is_empty())
    );
}
