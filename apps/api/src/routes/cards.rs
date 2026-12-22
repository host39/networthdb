use axum::Json;
use axum::extract::State;
use networthdb_contracts::{
    BenefitCondition, BenefitConfidence, BenefitStatus, CardBenefit, CardCatalog, CardSource,
    CardSummary, CatalogKind, ComparedBenefit, ConditionKind, DetailsResponse, ErrorResponse,
    ListResponse, RewardKind,
};
use networthdb_core::domains::cards::entities;
use networthdb_middleware::{Caller, HttpError, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::{details, list};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_cards))
        .routes(routes!(all_catalogs))
        .routes(routes!(get_catalog))
        .routes(routes!(compare_benefit))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct CardsQuery {
    tag: Option<String>,
}

#[utoipa::path(
    get,
    path = "/credit-cards/catalog",
    tag = "cards",
    security(("bearerAuth" = [])),
    params(CardsQuery),
    responses(
        (status = OK, description = "Cards with a catalog", body = ListResponse<CardSummary>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_cards(
    State(state): State<AppState>,
    _: Caller,
    QueryParams(query): QueryParams<CardsQuery>,
) -> Json<ListResponse<CardSummary>> {
    let cards = state.services.cards.list(query.tag.as_deref());
    list(cards.map(summary).collect())
}

#[utoipa::path(
    get,
    path = "/credit-cards/catalog/bulk",
    tag = "cards",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "Every catalog, to compare cards", body = ListResponse<CardCatalog>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn all_catalogs(State(state): State<AppState>, _: Caller) -> Json<ListResponse<CardCatalog>> {
    list(state.services.cards.list(None).map(contract).collect())
}

#[utoipa::path(
    get,
    path = "/credit-cards/catalog/{bank}/{variant}",
    tag = "cards",
    security(("bearerAuth" = [])),
    params(("bank" = String, Path), ("variant" = String, Path)),
    responses(
        (status = OK, description = "What the card offers", body = DetailsResponse<CardCatalog>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_catalog(
    State(state): State<AppState>,
    _: Caller,
    PathParams((bank, variant)): PathParams<(String, String)>,
) -> Result<Json<DetailsResponse<CardCatalog>>, HttpError> {
    let catalog = state.services.cards.get(&bank, &variant)?;
    Ok(details(contract(catalog)))
}

#[utoipa::path(
    get,
    path = "/credit-cards/benefits/{slot}",
    tag = "cards",
    security(("bearerAuth" = [])),
    params(("slot" = String, Path, description = "Such as `fees.joining`")),
    responses(
        (status = OK, description = "The benefit of every card", body = ListResponse<ComparedBenefit>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn compare_benefit(
    State(state): State<AppState>,
    _: Caller,
    PathParams(slot): PathParams<String>,
) -> Result<Json<ListResponse<ComparedBenefit>>, HttpError> {
    let cards = state.services.cards.compare(&slot)?.into_iter();
    let compared = cards.map(|(catalog, entry)| ComparedBenefit {
        card: summary(catalog),
        benefit: benefit(entry),
    });
    Ok(list(compared.collect()))
}

fn summary(catalog: &entities::CardCatalog) -> CardSummary {
    CardSummary {
        bank: catalog.bank.clone(),
        variant: catalog.variant.clone(),
        display_name: catalog.display_name.clone(),
        kind: match catalog.kind {
            entities::CatalogKind::Named => CatalogKind::Named,
            entities::CatalogKind::SoleProduct => CatalogKind::SoleProduct,
            entities::CatalogKind::ParserFallback => CatalogKind::ParserFallback,
        },
        reward_kind: match catalog.reward_kind {
            entities::RewardKind::Points => RewardKind::Points,
            entities::RewardKind::Cashback => RewardKind::Cashback,
            entities::RewardKind::PartnerWallet => RewardKind::PartnerWallet,
            entities::RewardKind::Mixed => RewardKind::Mixed,
            entities::RewardKind::Unknown => RewardKind::Unknown,
        },
        tags: catalog.tags.clone(),
        official_product_url: catalog.official_product_url.clone(),
        mitc_url: catalog.mitc_url.clone(),
    }
}

fn contract(catalog: &entities::CardCatalog) -> CardCatalog {
    let sources = catalog.sources.iter().map(|source| CardSource {
        url: source.url.clone(),
        retrieved_at: source.retrieved_at,
        label: source.label.clone(),
    });
    CardCatalog {
        card: summary(catalog),
        cobrand: catalog.cobrand.clone(),
        networks: catalog.networks.clone(),
        researched_at: catalog.researched_at,
        updated_at: catalog.updated_at,
        sources: sources.collect(),
        conflicts: catalog.conflicts.clone(),
        disclaimer: catalog.disclaimer.clone(),
        benefits: catalog.benefits.iter().map(benefit).collect(),
    }
}

fn benefit(benefit: &entities::Benefit) -> CardBenefit {
    let conditions = benefit.conditions.iter().map(|condition| BenefitCondition {
        kind: match condition.kind {
            entities::ConditionKind::Spend => ConditionKind::Spend,
            entities::ConditionKind::Cap => ConditionKind::Cap,
            entities::ConditionKind::Channel => ConditionKind::Channel,
            entities::ConditionKind::Merchant => ConditionKind::Merchant,
            entities::ConditionKind::Network => ConditionKind::Network,
            entities::ConditionKind::TxnRange => ConditionKind::TxnRange,
            entities::ConditionKind::Other => ConditionKind::Other,
        },
        summary: condition.summary.clone(),
    });
    CardBenefit {
        slot: benefit.slot.id.to_owned(),
        group: benefit.slot.group.to_owned(),
        label: benefit.slot.label.to_owned(),
        status: match benefit.status {
            entities::Status::Yes => BenefitStatus::Yes,
            entities::Status::Conditional => BenefitStatus::Conditional,
            entities::Status::Depends => BenefitStatus::Depends,
            entities::Status::Unknown => BenefitStatus::Unknown,
            entities::Status::NotOffered => BenefitStatus::NotOffered,
        },
        summary: benefit.summary.clone(),
        confidence: match benefit.confidence {
            entities::Confidence::VerifiedMitc => BenefitConfidence::VerifiedMitc,
            entities::Confidence::VerifiedProductPage => BenefitConfidence::VerifiedProductPage,
            entities::Confidence::Conflict => BenefitConfidence::Conflict,
            entities::Confidence::Unknown => BenefitConfidence::Unknown,
        },
        conditions: conditions.collect(),
        notes: benefit.notes.clone(),
    }
}
