//! Route modules. Each exposes `router()` with its OpenAPI-documented handlers; mount it here.

#[cfg(feature = "docs")]
pub mod docs;
pub mod health;
#[cfg(test)]
mod tests;

use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use networthdb_contracts::ErrorResponse;
use networthdb_database::DbPool;
use networthdb_middleware::{REQUEST_TIMEOUT, deadline, session_or_token};
use networthdb_routes::{Books, MAX_BODY_BYTES};
use rsauth::RsAuth;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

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
pub fn router(auth: &RsAuth, books: Books) -> OpenApiRouter<DbPool> {
    let v1 = networthdb_routes::shared()
        .route_layer(from_fn_with_state(auth.guard(), session_or_token))
        .merge(networthdb_routes::personal().route_layer(auth.guard()))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(books.clone());
    let usual = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(health::router())
        .nest("/api", auth.router())
        .nest("/api/v1", v1)
        .layer(from_fn_with_state(REQUEST_TIMEOUT, deadline));
    let backup = networthdb_routes::backup()
        .route_layer(auth.guard())
        .with_state(books);
    // utoipa fills `info.license` from the workspace `license` in Cargo.toml.
    usual.nest("/api/v1/backup", backup)
}
