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

use async_trait::async_trait;
use networthdb_core::domains::accounts::entities::{Account, AccountType, MailRules};
use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::ports::statement_reader::{
    NamedFile, StatementReader, StatementReading, SupportedBank,
};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, DomainResult};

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
        let Some(variant) = card(account) else {
            return MailRules::default();
        };
        let texts = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
        MailRules {
            subjects: texts(variant.mail_subjects),
            body_contains: texts(variant.mail_body),
            from_addresses: Vec::new(),
        }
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
        let owner = Owner::new(card, account);
        let passwords = account.secrets.passwords.clone();
        blocking(move || {
            let Some((parsed, text)) = parse(card, format, annual, &content, &passwords)? else {
                return Ok(None);
            };
            Ok(Some(StatementReading {
                foreign: !owner.is_named_in(&text),
                ..reading(parsed)
            }))
        })
        .await
    }

    async fn unpack(&self, account: &Account, content: Vec<u8>) -> DomainResult<Vec<NamedFile>> {
        let passwords = account.secrets.passwords.clone();
        blocking(move || archive::members(&content, &passwords)).await
    }
}

/// Runs `work` where it does not hold up other requests. A file that makes it panic is broken.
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
