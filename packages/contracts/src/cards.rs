use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Whether a card has a benefit. `depends`: it differs between the cards of the catalog.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum BenefitStatus {
    Yes,
    Conditional,
    Depends,
    Unknown,
    NotOffered,
}

/// What a benefit was checked against. MITC are the issuer's most important terms and conditions.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum BenefitConfidence {
    VerifiedMitc,
    VerifiedProductPage,
    Conflict,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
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

/// Which cards a catalog describes: one, the only one of a bank, or all without their own.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum CatalogKind {
    Named,
    SoleProduct,
    ParserFallback,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum RewardKind {
    Points,
    Cashback,
    PartnerWallet,
    Mixed,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BenefitCondition {
    pub kind: ConditionKind,
    pub summary: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CardBenefit {
    /// `fees.joining`; the same for every card.
    pub slot: String,
    pub group: String,
    pub label: String,
    pub status: BenefitStatus,
    /// `NA` when it is not offered.
    pub summary: String,
    pub confidence: BenefitConfidence,
    pub conditions: Vec<BenefitCondition>,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CardSummary {
    pub bank: String,
    pub variant: String,
    pub display_name: String,
    pub kind: CatalogKind,
    pub reward_kind: RewardKind,
    pub tags: Vec<String>,
    pub official_product_url: Option<String>,
    pub mitc_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CardSource {
    pub url: String,
    pub retrieved_at: Date,
    pub label: String,
}

/// What a credit card offers.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CardCatalog {
    #[serde(flatten)]
    pub card: CardSummary,
    pub cobrand: Option<String>,
    pub networks: Vec<String>,
    pub researched_at: Date,
    pub updated_at: Date,
    pub sources: Vec<CardSource>,
    /// Where the issuer's sources disagree.
    pub conflicts: Vec<String>,
    pub disclaimer: String,
    /// In the order to show them.
    pub benefits: Vec<CardBenefit>,
}

/// One benefit of one card, to compare it with the others.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, ToSchema)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ComparedBenefit {
    pub card: CardSummary,
    pub benefit: CardBenefit,
}
