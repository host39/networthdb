//! Browser adapter for an in-memory ledger supplied by the caller.

use std::collections::HashMap;

use jiff::civil::Date;
use networthdb_core::domains::accounts::entities::AccountType;
use networthdb_core::domains::ledger::entities::Transaction;
use networthdb_core::domains::ledger::query::LedgerSnapshot;
use networthdb_core::domains::ledger::repositories::TransactionFilter;
use networthdb_core::shared::types::PaginationOptions;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use wasm_bindgen::prelude::*;

/// This prototype handles a bounded snapshot in memory. It does not open or store books.
const TRIAL_ROWS: usize = 500_000;
const MAX_PAGE: u32 = 10_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    transactions: Vec<Transaction>,
    accounts: HashMap<Uuid, AccountType>,
}

#[derive(Serialize)]
struct Page<'a> {
    items: Vec<&'a Transaction>,
    total: u64,
}

#[wasm_bindgen]
pub struct BrowserLedger {
    ledger: LedgerSnapshot,
}

#[wasm_bindgen]
impl BrowserLedger {
    #[wasm_bindgen(constructor)]
    pub fn new(snapshot: &str) -> Result<Self, String> {
        let snapshot: Snapshot = decode(snapshot)?;
        if snapshot.transactions.len() > TRIAL_ROWS {
            return Err("The prototype can load up to 500,000 transactions.".to_owned());
        }
        Ok(Self {
            ledger: LedgerSnapshot::new(snapshot.transactions, snapshot.accounts),
        })
    }

    pub fn list(&self, filter: &str, limit: u32, offset: u32) -> Result<String, String> {
        if !(1..=MAX_PAGE).contains(&limit) {
            return Err("Limit is invalid.".to_owned());
        }
        let filter = read_filter(filter)?;
        let result = self
            .ledger
            .list(&filter, PaginationOptions { limit, offset });
        encode(&Page {
            items: result.items,
            total: result.total,
        })
    }

    /// Balances cross the JavaScript boundary as decimal strings, so no cents are lost.
    pub fn balance(&self, account: &str, on: &str) -> Result<String, String> {
        self.ledger
            .balance(account_id(account)?, date(on)?)
            .map(|balance| balance.to_string())
            .map_err(|error| error.to_string())
    }

    pub fn summary(&self, account: &str, filter: &str, today: &str) -> Result<String, String> {
        let result = self
            .ledger
            .summary(account_id(account)?, read_filter(filter)?, date(today)?)
            .map_err(|error| error.to_string())?;
        encode(&serde_json::json!({
            "from": result.range.from,
            "to": result.range.to,
            "opening": result.opening.to_string(),
            "closing": result.closing.to_string(),
            "amountCredit": result.credit.to_string(),
            "amountDebit": result.debit.to_string(),
            "transactionCount": result.count,
        }))
    }
}

fn read_filter(input: &str) -> Result<TransactionFilter, String> {
    let filter: TransactionFilter = decode(input)?;
    if filter.range.is_some_and(|range| range.from > range.to)
        || filter
            .amount_min
            .zip(filter.amount_max)
            .is_some_and(|(min, max)| min > max)
    {
        return Err("The filter bounds are invalid.".to_owned());
    }
    Ok(filter)
}

fn account_id(value: &str) -> Result<Uuid, String> {
    value
        .parse()
        .map_err(|_| "Account ID is invalid.".to_owned())
}

fn date(value: &str) -> Result<Date, String> {
    value.parse().map_err(|_| "Date is invalid.".to_owned())
}

fn decode<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, String> {
    serde_json::from_str(input).map_err(|_| "The input is invalid.".to_owned())
}

fn encode(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|_| "The ledger result could not be encoded.".to_owned())
}
