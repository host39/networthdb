//! Reads the statements that banks send: PDF, CSV and Excel files, alone or in ZIP archives.

mod archive;
mod banks;
mod error;
mod grid;
mod ownership;
mod pdf;
mod tables;
mod text;
mod workbook;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod worker;

use async_trait::async_trait;
use networthdb_core::domains::accounts::entities::{Account, AccountType, MailRules};
use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::ports::statement_reader::{
    NamedFile, StatementReader, StatementReading, SupportedBank,
};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, DomainResult};
use sha2::{Digest, Sha256};

#[cfg(target_os = "android")]
pub use crate::worker::{
    AndroidStatementWorkerFuture, enable_android_statement_worker, run_android_statement_worker,
};
#[cfg(target_os = "linux")]
pub use crate::worker::{STATEMENT_WORKER_ARG, enable_statement_worker, run_statement_worker};

use crate::banks::{ACCOUNT_BANKS, Parsed, VARIANTS, Variant};
use crate::error::FileError;
use crate::ownership::Owner;
use crate::text::dates::month_before;
use crate::workbook::Sheet;

/// Reads the statements of every bank in [`banks`].
#[derive(Clone, Copy, Debug, Default)]
pub struct BankStatementReader;

#[async_trait]
impl StatementReader for BankStatementReader {
    fn banks(&self) -> Vec<SupportedBank> {
        let cards = VARIANTS
            .chunk_by(|left, right| left.bank == right.bank)
            .map(|variants| SupportedBank {
                bank: variants[0].bank,
                variants: variants.iter().map(|variant| variant.name).collect(),
            });
        let others = ACCOUNT_BANKS.into_iter().map(|bank| SupportedBank {
            bank,
            variants: Vec::new(),
        });
        cards.chain(others).collect()
    }

    fn mail_rules(&self, account: &Account) -> MailRules {
        let domains = match account.bank.trim().to_ascii_lowercase().as_str() {
            "au" => &["aubank.in"][..],
            "axis" => &["axisbank.com"],
            "bandhan" => &["bandhanbank.com"],
            "bob" => &["bankofbaroda.in", "bobcard.co.in"],
            "canara" => &["canarabank.com"],
            "central" => &["centralbankofindia.co.in"],
            "csb" => &["csb.co.in"],
            "dbs" => &["dbs.com"],
            "federal" => &["federalbank.co.in"],
            "hdfc" => &["hdfcbank.com", "hdfcbank.net"],
            "hsbc" => &["hsbc.co.in", "hsbc.com"],
            "icici" => &["icicibank.com", "icicibank.co.in"],
            "idbi" => &["idbibank.in"],
            "idfc" => &["idfcfirstbank.com"],
            "indian" => &["indianbank.in"],
            "indusind" => &["indusind.com"],
            "iob" => &["iob.in"],
            "karnataka" => &["karnatakabank.com"],
            "kotak" => &["kotak.com"],
            "kvb" => &["kvb.co.in"],
            "onecard" => &["getonecard.app"],
            "pnb" => &["pnb.co.in", "pnbcard.in"],
            "rbl" => &["rblbank.com"],
            "sbi" => &["sbicard.com", "sbi.co.in"],
            "sib" => &["southindianbank.com"],
            "standard-chartered" => &["sc.com", "standardchartered.com"],
            "uco" => &["ucobank.com"],
            "union" => &["unionbankofindia.co.in"],
            "yes" => &["yesbank.in"],
            _ => &[],
        };
        let texts = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
        let from_addresses = texts(domains);
        let Some(variant) = card(account) else {
            return MailRules {
                from_addresses,
                ..MailRules::default()
            };
        };
        MailRules {
            subjects: texts(variant.mail_subjects),
            body_contains: texts(variant.mail_body),
            from_addresses,
        }
    }

    fn file_digest(&self, content: &[u8]) -> [u8; 32] {
        Sha256::digest(content).into()
    }

    async fn read(
        &self,
        account: &Account,
        format: FileFormat,
        annual: bool,
        content: Vec<u8>,
    ) -> DomainResult<Option<StatementReading>> {
        let card = card(account);
        // The statements of accounts are alike enough to read those of any bank.
        if card.is_none() && account.account_type != AccountType::Bank {
            return Ok(None);
        }
        let owner = Owner::new(account);
        let passwords = account.secrets.passwords.clone();
        #[cfg(target_os = "android")]
        {
            worker::read(card, format, annual, owner, passwords, content)
                .await
                .map_err(DomainError::from)
        }
        #[cfg(not(target_os = "android"))]
        {
            #[cfg(target_os = "linux")]
            if worker::executable().is_some() {
                return worker::read(card, format, annual, owner, passwords, content)
                    .await
                    .map_err(DomainError::from);
            }
            blocking(move || read_statement(card, format, annual, &content, &passwords, &owner))
                .await
        }
    }

    async fn unpack(&self, account: &Account, content: Vec<u8>) -> DomainResult<Vec<NamedFile>> {
        let passwords = account.secrets.passwords.clone();
        #[cfg(target_os = "android")]
        {
            worker::unpack(passwords, content)
                .await
                .map_err(DomainError::from)
        }
        #[cfg(not(target_os = "android"))]
        {
            #[cfg(target_os = "linux")]
            if worker::executable().is_some() {
                return worker::unpack(passwords, content)
                    .await
                    .map_err(DomainError::from);
            }
            blocking(move || archive::members(&content, &passwords)).await
        }
    }
}

fn read_statement(
    card: Option<&Variant>,
    format: FileFormat,
    annual: bool,
    content: &[u8],
    passwords: &[String],
    owner: &Owner,
) -> Result<Option<StatementReading>, FileError> {
    let Some((parsed, text)) = parse(card, format, annual, content, passwords)? else {
        return Ok(None);
    };
    Ok(Some(StatementReading {
        foreign: !owner.is_named_in(card, &text),
        ..reading(parsed)
    }))
}

/// Runs `work` where it does not hold up other requests. A file that makes it panic is broken.
#[cfg(not(target_os = "android"))]
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, FileError> + Send + 'static,
) -> DomainResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or(Err(FileError::Broken))
        .map_err(DomainError::from)
}

/// The reader of the account's card. `None` for other accounts and for the cards of other banks.
fn card(account: &Account) -> Option<&'static Variant> {
    (account.account_type == AccountType::CreditCard)
        .then(|| banks::find(&account.bank, account.variant.as_deref()))?
}

/// What a file says, and its text. `None` when no statement comes in such files.
fn parse(
    card: Option<&Variant>,
    format: FileFormat,
    annual: bool,
    content: &[u8],
    passwords: &[String],
) -> Result<Option<(Parsed, String)>, FileError> {
    let layout = card.and_then(|card| card.layout.as_ref());
    let pages = match format {
        FileFormat::Pdf => {
            let pages = pdf::pages(content, passwords)?;
            if let Some(layout) = layout {
                let text = (layout.clean)(&grid::text(&pages));
                return Ok(Some((layout.parse(&text, annual)?, text)));
            }
            pages
        }
        FileFormat::Csv => {
            let text = String::from_utf8_lossy(content).replace("\r\n", "\n");
            // The export of a bank's website has a separator that the text readers do not know.
            if let Some(layout) = layout.filter(|_| !text.contains(workbook::WIDE_SEPARATOR)) {
                return Ok(Some((layout.parse(&text, annual)?, text)));
            }
            vec![Sheet::from_text(&text)?.lines()]
        }
        FileFormat::Xlsx | FileFormat::Xls => {
            let sheet = Sheet::open(content, passwords)?;
            if let Some((layout, write)) =
                layout.and_then(|layout| Some((layout, layout.workbook?)))
            {
                let text = write(&sheet, annual);
                return Ok(Some((layout.parse(&text, annual)?, text)));
            }
            vec![sheet.lines()]
        }
        FileFormat::Zip => return Ok(None),
    };
    let parsed = match card {
        Some(_) => tables::card(&pages, annual)?,
        None => tables::account(&pages)?,
    };
    Ok(Some((parsed, grid::text(&pages))))
}

fn reading(parsed: Parsed) -> StatementReading {
    let span = parsed.span;
    let range = span.to.map(|to| {
        let from = span.from.unwrap_or_else(|| month_before(to));
        DateRange {
            from: from.min(to),
            to: to.max(from),
        }
    });
    StatementReading {
        period: parsed.period,
        range,
        approximate: span.from.is_none(),
        opening_balance: parsed.opening,
        closing_balance: parsed.closing,
        rows: parsed.rows,
        foreign: false,
    }
}

#[cfg(test)]
mod tests;
