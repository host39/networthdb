//! Reads the statements that banks send: PDF, CSV and Excel files, alone or in ZIP archives.

mod archive;
mod banks;
mod error;
mod ownership;
mod pdf;
mod text;
mod workbook;

use async_trait::async_trait;
use networthdb_core::domains::accounts::entities::{Account, MailRules};
use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::ports::statement_reader::{
    NamedFile, StatementReader, StatementReading, SupportedBank,
};
use networthdb_core::shared::dates::DateRange;
use networthdb_core::{DomainError, DomainResult};

use crate::banks::{Parsed, VARIANTS, Variant};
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
        VARIANTS
            .chunk_by(|left, right| left.bank == right.bank)
            .map(|variants| SupportedBank {
                bank: variants[0].bank,
                variants: variants.iter().map(|variant| variant.name).collect(),
            })
            .collect()
    }

    fn mail_rules(&self, account: &Account) -> MailRules {
        let Some(variant) = banks::find(&account.bank, account.variant.as_deref()) else {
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
        let Some(variant) = banks::find(&account.bank, account.variant.as_deref()) else {
            return Ok(None);
        };
        let owner = Owner::new(variant, account);
        let passwords = account.secrets.passwords.clone();
        blocking(move || {
            let Some(text) = text(variant, format, annual, &content, &passwords)? else {
                return Ok(None);
            };
            Ok(Some(StatementReading {
                foreign: !owner.is_named_in(&text),
                ..reading(variant.layout.parse(&text, annual))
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

/// The text of a statement, cleaned. `None` when the bank sends no such files.
fn text(
    variant: &Variant,
    format: FileFormat,
    annual: bool,
    content: &[u8],
    passwords: &[String],
) -> Result<Option<String>, FileError> {
    let layout = &variant.layout;
    let text = match format {
        FileFormat::Pdf => (layout.clean)(&pdf::text(content, passwords)?),
        FileFormat::Csv => String::from_utf8_lossy(content).replace("\r\n", "\n"),
        FileFormat::Xlsx => match layout.workbook {
            Some(text) => text(&Sheet::open(content, passwords)?, annual),
            None => return Ok(None),
        },
        FileFormat::Zip | FileFormat::Txt | FileFormat::Transactions => return Ok(None),
    };
    Ok(Some(text))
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
