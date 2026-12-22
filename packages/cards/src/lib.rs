//! The benefit catalogs in `data/`, built into the program.
//!
//! `data/README.md` says how to change them.

use networthdb_core::domains::cards::entities::CardCatalog;
use networthdb_core::domains::cards::services::CardService;
use networthdb_core::{DomainError, DomainResult};

macro_rules! catalogs {
    ($($card:literal),+ $(,)?) => {
        [$(($card, include_str!(concat!("../data/", $card, "/catalog.json")))),+]
    };
}

const CATALOGS: [(&str, &str); 27] = catalogs![
    "bob/default",
    "bob/easy",
    "csb/default",
    "csb/edge",
    "federal/default",
    "federal/edge",
    "federal/signet",
    "hdfc/default",
    "hdfc/diners-privilege",
    "hdfc/regalia",
    "hdfc/regalia-gold",
    "hdfc/swiggy",
    "hdfc/tata-neu-infinity",
    "icici/amazon",
    "icici/coral",
    "icici/default",
    "icici/platinum",
    "idfc/default",
    "idfc/wow",
    "indusind/amex-epay",
    "indusind/auraedge",
    "indusind/default",
    "onecard/default",
    "pnb/default",
    "pnb/platinum",
    "yes/ace",
    "yes/default",
];

pub fn load() -> DomainResult<CardService> {
    let catalogs = CATALOGS.into_iter().map(|(card, json)| {
        let catalog = CardCatalog::parse(json)?;
        if catalog.key() == card {
            Ok(catalog)
        } else {
            Err(DomainError::internal(
                "cards.catalog.misplaced",
                format!("{card} holds {}", catalog.key()),
            ))
        }
    });
    Ok(CardService::new(catalogs.collect::<DomainResult<_>>()?))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use networthdb_core::domains::cards::entities::{CatalogKind, Status};
    use networthdb_core::ports::statement_reader::StatementReader;
    use networthdb_statements::BankStatementReader;

    use super::*;

    /// Nobody has looked up yet what these cards offer.
    const WITHOUT_CATALOG: [&str; 3] = ["axis/default", "kotak/default", "sbi/default"];

    #[test]
    fn every_card_with_a_reader_has_a_catalog() {
        let cards = load().expect("valid catalogs");
        let catalogs = cards.list(None).map(CardCatalog::key);
        let catalogs: BTreeSet<String> =
            catalogs.chain(WITHOUT_CATALOG.map(str::to_owned)).collect();
        let readers = BankStatementReader.banks().into_iter().flat_map(|bank| {
            let variants = bank.variants.into_iter();
            variants.map(move |variant| format!("{}/{variant}", bank.bank))
        });
        assert_eq!(catalogs, readers.collect());
    }

    #[test]
    fn every_file_is_built_in() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        let folders = |path: &Path| {
            let entries = std::fs::read_dir(path).expect("readable");
            let paths = entries.map(|entry| entry.expect("readable").path());
            paths.filter(|path| path.is_dir()).collect::<Vec<_>>()
        };
        let mut found = BTreeSet::new();
        for card in folders(&data).iter().flat_map(|bank| folders(bank)) {
            let key = card.strip_prefix(&data).expect("inside");
            found.insert(key.to_str().expect("text").to_owned());
        }
        assert_eq!(found, CATALOGS.map(|(card, _)| card.to_owned()).into());
        let template = std::fs::read_to_string(data.join("template.json")).expect("readable");
        CardCatalog::parse(&template).expect("a valid template");
    }

    #[test]
    fn a_catalog_for_all_other_cards_promises_no_lounge() {
        let cards = load().expect("valid catalogs");
        for catalog in cards.list(None) {
            if catalog.kind == CatalogKind::ParserFallback {
                let mut benefits = catalog.benefits.iter();
                let promised = benefits.find(|benefit| {
                    benefit.slot.id.starts_with("lounge.") && benefit.status == Status::Yes
                });
                assert_eq!(promised, None, "{}", catalog.key());
            }
        }
    }
}
