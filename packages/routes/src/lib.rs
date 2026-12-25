//! The `/api/v1` routes over the core's services.
//!
//! They know neither the database nor the sign-in. The server mounts them on Postgres behind
//! rsauth, and the apps mount them on the database of the device for an encrypted account
//! (`docs/adr/014-linux-and-android-apps.md`), so both answer alike.

mod accounts;
mod backup;
mod cards;
mod dashboard;
mod jobs;
mod limits;
mod mail;
mod rules;
mod settings;
mod state;
mod statements;
mod taxonomy;
mod transactions;

use networthdb_contracts::{DetailsResponse, ListResponse};
use utoipa_axum::router::OpenApiRouter;

pub use crate::backup::{
    MAX_BACKUP_BYTES, MAX_RESTORE_PASSWORD_BYTES, PreparedRestore, RESTORE_TIMEOUT, RestoreUpload,
    restore, restore_busy, restore_field,
};
pub use crate::jobs::JobRunner;
pub use crate::state::{Books, Repositories, Services};

/// A statement file, or a full batch of transactions.
pub const MAX_BODY_BYTES: usize = 20 * 1024 * 1024;

/// What a person and a program with an access token may both use.
pub fn shared() -> OpenApiRouter<Books> {
    accounts::router()
        .merge(cards::router())
        .merge(dashboard::router())
        .merge(mail::jobs())
        .merge(rules::router())
        .merge(statements::router())
        .merge(taxonomy::router())
        .merge(transactions::router())
}

/// For the person alone. A mail source says where a password is sent.
pub fn personal() -> OpenApiRouter<Books> {
    mail::sources()
        .merge(settings::router())
        .merge(statements::review())
}

/// For the person alone, under `/backup`: every record at once, with more time than other routes.
pub fn exports() -> OpenApiRouter<Books> {
    backup::exports()
}

/// The way back, under `/backup` too. It brings its own limits for the size and the time of a
/// request, and reads the body as it arrives: its guard has to stream.
pub fn restores() -> OpenApiRouter<Books> {
    backup::restores()
}

fn details<T>(data: T) -> axum::Json<DetailsResponse<T>> {
    axum::Json(DetailsResponse { data })
}

fn list<T>(items: Vec<T>) -> axum::Json<ListResponse<T>> {
    let total = items.len() as u64;
    axum::Json(ListResponse { items, total })
}
