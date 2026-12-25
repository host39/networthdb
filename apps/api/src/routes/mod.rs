//! Route modules. Each exposes `router()` with its OpenAPI-documented handlers; mount it here.

#[cfg(feature = "docs")]
pub mod docs;
pub mod encryption;
pub mod health;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_device;
#[cfg(test)]
mod tests_server_limits;

use std::sync::Arc;

use axum::Extension;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};
use networthdb_contracts::ErrorResponse;
use networthdb_database::DbPool;
use networthdb_middleware::{REQUEST_TIMEOUT, deadline, session_or_token};
use networthdb_routes::MAX_BODY_BYTES;
use rsauth::RsAuth;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::routes::encryption::{Encryption, no_raw_disable, plaintext_only};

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
        (name = "encryption", description = "Accounts whose records only the apps can read"),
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
/// - `/api/v1/encryption/*`: for sessions only, and the only ones for an encrypted account
pub fn router(auth: &RsAuth, encryption: Encryption) -> OpenApiRouter<DbPool> {
    let books = encryption.books.clone();
    let gate = from_fn_with_state(encryption.clone(), plaintext_only);
    let v1 = networthdb_routes::shared()
        .route_layer(gate.clone())
        .route_layer(from_fn_with_state(auth.guard(), session_or_token))
        .merge(
            networthdb_routes::personal()
                .route_layer(gate.clone())
                .route_layer(auth.guard()),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(books.clone());
    let usual = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(health::router())
        .nest("/api", auth.router().layer(from_fn(no_raw_disable)))
        .nest("/api/v1", v1)
        .layer(from_fn_with_state(REQUEST_TIMEOUT, deadline));
    let backup = networthdb_routes::exports()
        .route_layer(gate.clone())
        .route_layer(auth.guard())
        .merge(
            networthdb_routes::restores()
                .route_layer(gate)
                .route_layer(Extension(Arc::clone(auth.service())))
                .route_layer(auth.guard().stream()),
        )
        .with_state(books);
    // utoipa fills `info.license` from the workspace `license` in Cargo.toml.
    let encryption = encryption::router(auth, encryption);
    usual
        .nest("/api/v1/backup", backup)
        .nest("/api/v1/encryption", encryption.with_state(()))
}
