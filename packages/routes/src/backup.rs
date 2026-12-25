use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::HeaderName;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::middleware::from_fn_with_state;
use futures_util::stream::try_unfold;
use networthdb_contracts::{DetailsResponse, ErrorResponse, ExportBackupRequest, RestoredBackup};
use networthdb_core::domains::backup::services::Restored;
use networthdb_core::{Clock, DomainError, DomainResult, SystemClock, UserId};
use networthdb_middleware::{Caller, FormBody, HttpError, JsonBody, Session, deadline};
use tokio::sync::Semaphore;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::details;
use crate::state::Books;

pub const MAX_BACKUP_BYTES: usize = 512 * 1024 * 1024;
/// For the upload and the restore together.
pub const RESTORE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// A backup is in memory while it is restored, so only one is at a time.
static RESTORES: Semaphore = Semaphore::const_new(1);

pub fn exports() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(export_backup))
        .layer(from_fn_with_state(RESTORE_TIMEOUT, deadline))
}

pub fn restores() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(restore_backup))
        .layer(DefaultBodyLimit::max(MAX_BACKUP_BYTES))
        .layer(from_fn_with_state(RESTORE_TIMEOUT, deadline))
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only documents the form")]
struct RestoreForm {
    /// The password of the backup.
    password: String,
    /// `true` when the caller knows that the backup replaces everything they have.
    replace: Option<bool>,
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[utoipa::path(
    post,
    path = "/export",
    tag = "backup",
    security(("bearerAuth" = [])),
    request_body = ExportBackupRequest,
    responses(
        (status = OK, description = "An encrypted ZIP archive", content_type = "application/zip"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn export_backup(
    State(state): State<Books>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<ExportBackupRequest>,
) -> Result<([(HeaderName, String); 2], Body), HttpError> {
    let export = state.services.backup.export(user, &body.password).await?;
    let pieces = try_unfold(export, async |mut export| {
        let piece = export.next().await.inspect_err(|error| {
            // The answer has started, so the client only sees that it stops.
            tracing::error!(error = %error, "api.backup.export.failed");
        })?;
        Ok::<_, DomainError>(piece.map(|piece| (piece, export)))
    });
    let name = format!("networthdb-{}.zip", SystemClock.today());
    let headers = [
        (CONTENT_TYPE, "application/zip".to_owned()),
        (
            CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
    ];
    Ok((headers, Body::from_stream(pieces)))
}

#[utoipa::path(
    post,
    path = "/restore",
    tag = "backup",
    security(("bearerAuth" = [])),
    request_body(content = RestoreForm, content_type = "multipart/form-data"),
    responses(
        (status = OK, description = "The backup is in place of what the caller had", body = DetailsResponse<RestoredBackup>),
        (status = "4XX", description = "Refused. Nothing has changed", body = ErrorResponse)
    )
)]
async fn restore_backup(
    State(state): State<Books>,
    Caller(user): Caller,
    session: Session,
    FormBody(mut form): FormBody,
) -> Result<Json<DetailsResponse<RestoredBackup>>, HttpError> {
    let mut file = None;
    let mut password = String::new();
    let mut replace = false;
    while let Some(field) = form.next_field().await? {
        match field.name() {
            Some("file") => file = Some(field.bytes().await?),
            Some("password") => password = field.text().await?,
            Some("replace") => replace = field.text().await? == "true",
            _ => {}
        }
    }
    session.check().await?;
    let file =
        file.ok_or_else(|| DomainError::validation("A field is missing.").with_field("file"))?;
    let restored = restore(&state, user, &password, file.into(), replace).await?;
    Ok(details(RestoredBackup {
        accounts: restored.accounts as u64,
        transactions: restored.transactions as u64,
        statements: restored.statements as u64,
        files: restored.files as u64,
    }))
}

pub async fn restore(
    state: &Books,
    user: UserId,
    password: &str,
    file: Vec<u8>,
    replace: bool,
) -> DomainResult<Restored> {
    let _turn = RESTORES.try_acquire().map_err(|_| {
        DomainError::business_rule(
            "Another restore is running. Try again later.",
            "RESTORE_BUSY",
        )
    })?;
    let backup = &state.services.backup;
    backup.restore(user, password, file, replace).await
}
