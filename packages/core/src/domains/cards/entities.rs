use jiff::civil::Date;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::shared::errors::{BoxError, DomainError, DomainResult};

const SCHEMA_VERSION: u64 = 1;
const NOT_OFFERED: &str = "NA";

/// Whether a card has a benefit.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Yes,
    Conditional,
    /// It differs between the cards that the catalog stands for.
    Depends,
    Unknown,
    #[serde(rename = "NA")]
    NotOffered,
}

/// What a benefit was checked against. MITC are the issuer's most important terms and conditions.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    VerifiedMitc,
    VerifiedProductPage,
    /// The issuer's sources disagree.
    Conflict,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConditionKind {
    Spend,
    Cap,
    Channel,
    Merchant,
    Network,
    TxnRange,
    Other,
}

/// Which cards a catalog describes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CatalogKind {
    Named,
    /// The bank has one card.
    SoleProduct,
    /// Every card of the bank without a catalog of its own.
    ParserFallback,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RewardKind {
    Points,
    Cashback,
    PartnerWallet,
    Mixed,
    Unknown,
}

/// A line of the comparison between cards.
#[derive(Debug, Eq, PartialEq)]
pub struct Slot {
    /// Its place in the file: `group.field`, or the group alone.
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

const fn slot(id: &'static str, group: &'static str, label: &'static str) -> Slot {
    Slot { id, group, label }
}

/// In the order to show them.
pub static SLOTS: [Slot; 23] = [
    slot("fees.joining", "Fees", "Joining fee"),
    slot("fees.annual", "Fees", "Annual fee"),
    slot("fees.annual_waiver", "Fees", "Annual fee waiver"),
    slot("fees.forex", "Fees", "Forex markup"),
    slot("fees.fuel_surcharge", "Fees", "Fuel surcharge"),
    slot("rewards.base_earn", "Rewards", "Base earn"),
    slot("rewards.accelerated", "Rewards", "Accelerated earn"),
    slot("rewards.upi", "Rewards", "UPI"),
    slot("rewards.redemption", "Rewards", "Redemption"),
    slot("rewards.expiry", "Rewards", "Point expiry"),
    slot("lounge.summary", "Lounge", "Overview"),
    slot("lounge.domestic", "Lounge", "Domestic airport"),
    slot("lounge.international", "Lounge", "International airport"),
    slot("lounge.railway", "Lounge", "Railway"),
    slot("lifestyle.dining", "Lifestyle", "Dining"),
    slot("lifestyle.movies", "Lifestyle", "Movies"),
    slot("lifestyle.golf", "Lifestyle", "Golf"),
    slot("lifestyle.concierge", "Lifestyle", "Concierge"),
    slot("insurance.travel", "Insurance", "Travel insurance"),
    slot("insurance.accident", "Insurance", "Accident cover"),
    slot("insurance.card_protect", "Insurance", "Card protection"),
    slot("milestones", "Milestones", "Milestones"),
    slot("welcome", "Welcome benefits", "Welcome benefits"),
];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    #[serde(rename = "type")]
    pub kind: ConditionKind,
    pub summary: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Benefit {
    pub slot: &'static Slot,
    pub status: Status,
    pub summary: String,
    pub confidence: Confidence,
    pub conditions: Vec<Condition>,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub retrieved_at: Date,
    pub label: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardCatalog {
    pub bank: String,
    pub variant: String,
    pub display_name: String,
    pub kind: CatalogKind,
    pub reward_kind: RewardKind,
    pub tags: Vec<String>,
    pub official_product_url: Option<String>,
    pub mitc_url: Option<String>,
    pub cobrand: Option<String>,
    pub networks: Vec<String>,
    pub researched_at: Date,
    pub updated_at: Date,
    pub sources: Vec<Source>,
    pub conflicts: Vec<String>,
    pub disclaimer: String,
    /// One for each of [`SLOTS`], in that order.
    pub benefits: Vec<Benefit>,
}

#[derive(Deserialize)]
struct CatalogFile {
    schema_version: u64,
    registry_key: String,
    bank: String,
    variant: String,
    display_name: String,
    default_kind: CatalogKind,
    reward_kind: RewardKind,
    tags: Vec<String>,
    official_product_url: Option<String>,
    mitc_url: Option<String>,
    cobrand: Option<String>,
    networks: Vec<String>,
    researched_at: Date,
    updated_at: Date,
    sources: Vec<Source>,
    conflicts: Vec<String>,
    disclaimer: String,
    #[serde(flatten)]
    benefits: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BenefitFile {
    status: Status,
    summary: String,
    confidence: Confidence,
    #[serde(default)]
    conditions: Vec<Condition>,
    notes: Option<String>,
}

impl CardCatalog {
    pub fn parse(json: &str) -> DomainResult<Self> {
        let mut file: CatalogFile = read(json.parse().map_err(invalid)?)?;
        let benefits = SLOTS
            .iter()
            .map(|slot| Benefit::take(slot, &mut file.benefits))
            .collect::<DomainResult<_>>()?;
        file.benefits
            .retain(|_, rest| rest.as_object().is_none_or(|group| !group.is_empty()));
        if let Some(name) = file.benefits.keys().next() {
            return Err(invalid(format!("{name} is not a known field")));
        }
        let catalog = Self {
            bank: file.bank,
            variant: file.variant,
            display_name: file.display_name,
            kind: file.default_kind,
            reward_kind: file.reward_kind,
            tags: file.tags,
            official_product_url: file.official_product_url,
            mitc_url: file.mitc_url,
            cobrand: file.cobrand,
            networks: file.networks,
            researched_at: file.researched_at,
            updated_at: file.updated_at,
            sources: file.sources,
            conflicts: file.conflicts,
            disclaimer: file.disclaimer,
            benefits,
        };
        if file.schema_version != SCHEMA_VERSION {
            return Err(invalid("schema_version is not supported"));
        }
        if file.registry_key != catalog.key() {
            return Err(invalid("registry_key is not bank/variant"));
        }
        catalog.check()?;
        Ok(catalog)
    }

    /// `bank/variant`.
    pub fn key(&self) -> String {
        format!("{}/{}", self.bank, self.variant)
    }

    fn check(&self) -> DomainResult<()> {
        let texts = [&self.bank, &self.variant, &self.display_name]
            .into_iter()
            .chain([&self.disclaimer])
            .chain(&self.cobrand)
            .chain(&self.tags)
            .chain(&self.networks)
            .chain(&self.conflicts)
            .chain(self.sources.iter().map(|source| &source.label));
        if texts.into_iter().any(|text| text.trim().is_empty()) {
            return Err(invalid("a text is empty"));
        }
        if self.sources.is_empty() {
            return Err(invalid("sources is empty"));
        }
        let mut links = (self.sources.iter().map(|source| &source.url))
            .chain(&self.official_product_url)
            .chain(&self.mitc_url);
        match links.find(|url| !url.starts_with("https://")) {
            Some(url) => Err(invalid(format!("{url} is not an https link"))),
            None => Ok(()),
        }
    }
}

impl Benefit {
    /// Moves the benefit out of the catalog, so that what stays behind is unknown.
    fn take(slot: &'static Slot, catalog: &mut Map<String, Value>) -> DomainResult<Self> {
        let value = match slot.id.split_once('.') {
            Some((group, field)) => catalog
                .get_mut(group)
                .and_then(Value::as_object_mut)
                .and_then(|group| group.remove(field)),
            None => catalog.remove(slot.id),
        };
        let value = value.ok_or_else(|| invalid(format!("{} is missing", slot.id)))?;
        let file: BenefitFile = read(value)?;
        let conditions = file.conditions.iter().map(|condition| &condition.summary);
        let mut texts = conditions.chain([&file.summary]).chain(&file.notes);
        let has_blank = texts.any(|text| text.trim().is_empty());
        drop(texts);
        if has_blank {
            return Err(invalid(format!("a text of {} is empty", slot.id)));
        }
        if (file.status == Status::NotOffered) != (file.summary == NOT_OFFERED) {
            return Err(invalid(format!(
                "status and summary of {} disagree on {NOT_OFFERED}",
                slot.id
            )));
        }
        Ok(Self {
            slot,
            status: file.status,
            summary: file.summary,
            confidence: file.confidence,
            conditions: file.conditions,
            notes: file.notes,
        })
    }
}

fn read<T: DeserializeOwned>(value: Value) -> DomainResult<T> {
    serde_json::from_value(value).map_err(invalid)
}

fn invalid(error: impl Into<BoxError>) -> DomainError {
    DomainError::internal("cards.catalog.invalid", error)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn catalog() -> Value {
        let mut catalog = json!({
            "schema_version": 1,
            "registry_key": "example/gold",
            "bank": "example",
            "variant": "gold",
            "display_name": "Gold",
            "default_kind": "named",
            "reward_kind": "points",
            "tags": [],
            "networks": ["Visa"],
            "researched_at": "2026-10-04",
            "updated_at": "2026-10-04",
            "sources": [{
                "url": "https://example.com/",
                "retrieved_at": "2026-10-04",
                "label": "Product page"
            }],
            "conflicts": [],
            "disclaimer": "The issuer prevails.",
        });
        let benefit = json!({ "status": "NA", "summary": "NA", "confidence": "unknown" });
        for slot in &SLOTS {
            let mut place = &mut catalog;
            for name in slot.id.split('.') {
                place = &mut place[name];
            }
            *place = benefit.clone();
        }
        catalog
    }

    #[test]
    fn reads_the_benefits_in_order() {
        let catalog = CardCatalog::parse(&catalog().to_string()).expect("valid");
        assert_eq!(catalog.key(), "example/gold");
        let slots = catalog.benefits.iter().map(|benefit| benefit.slot);
        assert!(slots.eq(&SLOTS));
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        let changes: [(&str, Value); 9] = [
            ("/schema_version", json!(2)),
            ("/registry_key", json!("example/silver")),
            ("/updated_at", json!("2026-02-30")),
            ("/display_name", json!(" ")),
            ("/sources", json!([])),
            ("/sources/0/url", json!("http://example.com/")),
            ("/fees/joining/status", json!("yes")),
            ("/fees/joining", json!(null)),
            ("/lounge", json!({ "summary": {} })),
        ];
        for (place, value) in changes {
            let mut changed = catalog();
            *changed.pointer_mut(place).expect("exists") = value;
            assert!(CardCatalog::parse(&changed.to_string()).is_err(), "{place}");
        }
        for place in ["", "/fees", "/welcome"] {
            let mut changed = catalog();
            changed.pointer_mut(place).expect("exists")["extra"] = json!("new");
            assert!(CardCatalog::parse(&changed.to_string()).is_err(), "{place}");
        }
    }
}
