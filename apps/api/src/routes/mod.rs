//! Route modules. Each exposes `router()` with its OpenAPI-documented handlers; mount it here.

pub mod accounts;
pub mod backup;
pub mod cards;
pub mod dashboard;
#[cfg(feature = "docs")]
pub mod docs;
pub mod health;
pub mod mail;
pub mod rules;
pub mod settings;
pub mod statements;
pub mod taxonomy;
#[cfg(test)]
mod tests;
pub mod transactions;

use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use networthdb_contracts::{DetailsResponse, ErrorResponse, ListResponse};
use networthdb_middleware::{REQUEST_TIMEOUT, deadline, session_or_token};
use rsauth::RsAuth;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::config::AppState;

/// A statement file, or a full batch of transactions.
const MAX_BODY_BYTES: usize = 20 * 1024 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "NetworthDB API",
        version = "0.0.0",
        description = "Accounts, statements, transactions and net worth. Amounts are integers in minor units."
    ),
    tags(
        (name = "health", description = "Liveness and readiness checks"),
        (name = "accounts", description = "Instrument and system accounts"),
        (name = "cards", description = "What credit cards offer"),
        (name = "transactions", description = "The ledger of an account"),
        (name = "statements", description = "Statement files and the periods they cover"),
        (name = "mail", description = "Mailboxes with statements, and the jobs that read them"),
        (name = "backup", description = "Everything the caller has, in one file and back"),
        (name = "taxonomy", description = "Categories and tags"),
        (name = "rules", description = "Rules that change transactions"),
        (name = "dashboard", description = "Cashflow and net worth"),
        (name = "settings", description = "Settings of the client apps")
    ),
    components(schemas(ErrorResponse))
)]
pub struct ApiDoc;

/// Every documented route, collected into one router plus the OpenAPI document:
///
/// - `/`, `/health`, `/health/ready`: public
/// - `/api/auth/*`, `/api/admin/*`: rsauth's own routes
/// - `/api/v1/*`: for sessions and access tokens
/// - `/api/v1/backup/*`, `/api/v1/settings`, `/api/v1/sources/*`: for sessions only. A backup is
///   every record at once, and a mail source says where the server sends a password.
pub fn router(auth: &RsAuth) -> OpenApiRouter<AppState> {
    let v1 = accounts::router()
        .merge(cards::router())
        .merge(dashboard::router())
        .merge(mail::jobs())
        .merge(rules::router())
        .merge(statements::router())
        .merge(taxonomy::router())
        .merge(transactions::router())
        .route_layer(from_fn_with_state(auth.guard(), session_or_token))
        .merge(
            mail::sources()
                .merge(settings::router())
                .route_layer(auth.guard()),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES));
    let usual = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(health::router())
        .nest("/api", auth.router())
        .nest("/api/v1", v1)
        .layer(from_fn_with_state(REQUEST_TIMEOUT, deadline));
    let backup = backup::router().route_layer(auth.guard());
    // utoipa fills `info.license` from the workspace `license` in Cargo.toml.
    usual.nest("/api/v1/backup", backup)
}

fn details<T>(data: T) -> axum::Json<DetailsResponse<T>> {
    axum::Json(DetailsResponse { data })
}

fn list<T>(items: Vec<T>) -> axum::Json<ListResponse<T>> {
    let total = items.len() as u64;
    axum::Json(ListResponse { items, total })
}
