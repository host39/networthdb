use std::collections::BTreeMap;

use crate::domains::accounts::entities::DEFAULT_VARIANT;
use crate::domains::cards::entities::{Benefit, CardCatalog, SLOTS};
use crate::shared::errors::{DomainError, DomainResult};

/// The catalogs by bank and variant.
#[derive(Clone, Debug, Default)]
pub struct CardService {
    catalogs: BTreeMap<(String, String), CardCatalog>,
}

impl CardService {
    pub fn new(catalogs: Vec<CardCatalog>) -> Self {
        let catalogs = catalogs.into_iter();
        Self {
            catalogs: catalogs
                .map(|catalog| ((catalog.bank.clone(), catalog.variant.clone()), catalog))
                .collect(),
        }
    }

    /// Every catalog, or those with `tag`.
    pub fn list(&self, tag: Option<&str>) -> impl Iterator<Item = &CardCatalog> {
        self.catalogs
            .values()
            .filter(move |catalog| tag.is_none_or(|tag| catalog.tags.iter().any(|own| own == tag)))
    }

    pub fn get(&self, bank: &str, variant: &str) -> DomainResult<&CardCatalog> {
        self.find(bank, variant)
            .ok_or_else(|| DomainError::not_found("Card", format!("{bank}/{variant}")))
    }

    /// One benefit of every card.
    pub fn compare(&self, slot: &str) -> DomainResult<Vec<(&CardCatalog, &Benefit)>> {
        let position = SLOTS
            .iter()
            .position(|known| known.id == slot)
            .ok_or_else(|| DomainError::not_found("Benefit", slot))?;
        let catalogs = self.catalogs.values();
        Ok(catalogs
            .map(|catalog| (catalog, &catalog.benefits[position]))
            .collect())
    }

    /// The name of a card, or of the bank's other cards when it has no catalog of its own.
    pub fn title(&self, bank: &str, variant: Option<&str>) -> Option<&str> {
        variant
            .and_then(|variant| self.find(bank, variant))
            .or_else(|| self.find(bank, DEFAULT_VARIANT))
            .map(|catalog| catalog.display_name.as_str())
    }

    fn find(&self, bank: &str, variant: &str) -> Option<&CardCatalog> {
        let key = |text: &str| text.trim().to_lowercase();
        self.catalogs.get(&(key(bank), key(variant)))
    }
}
