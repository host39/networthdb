use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::multipart::Field;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::HeaderName;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::middleware::from_fn_with_state;
use futures_util::stream::try_unfold;
use networthdb_contracts::{DetailsResponse, ErrorResponse, ExportBackupRequest, RestoredBackup};
use networthdb_core::domains::backup::services::{RestoreMode, Restored};
use networthdb_core::{Clock, DomainError, DomainResult, SystemClock, UserId};
use networthdb_middleware::{Caller, FormBody, HttpError, JsonBody, Session, deadline};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Semaphore, SemaphorePermit};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::details;
use crate::limits::{UserSlot, UserSlots};
use crate::state::Books;

pub const MAX_BACKUP_BYTES: usize = 512 * 1024 * 1024;
/// For the upload and the restore together.
pub const RESTORE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// A backup is in memory while it is restored, so only one is at a time.
static RESTORES: Semaphore = Semaphore::const_new(1);
static UPLOADS: UserSlots = UserSlots::new();
pub const MAX_RESTORE_PASSWORD_BYTES: usize = 4096;
const MAX_REPLACE_BYTES: usize = 5;

/// One staged backup. Its private, unnamed file closes on cancellation or reply.
pub struct RestoreUpload {
    file: Option<File>,
    _slot: UserSlot<'static>,
}

impl RestoreUpload {
    pub fn try_begin(user: UserId) -> Option<Self> {
        let slot = UPLOADS.take(user)?;
        Some(Self {
            file: None,
            _slot: slot,
        })
    }

    pub async fn read(&mut self, books: &Books, mut field: Field<'_>) -> Result<(), HttpError> {
        if self.file.is_some() {
            return Err(DomainError::validation("Upload one backup file.")
                .with_field("file")
                .into());
        }
        let file = match books.upload_dir() {
            Some(directory) => tempfile::tempfile_in(directory),
            None => tempfile::tempfile(),
        };
        let mut file = File::from_std(file.map_err(upload_failed)?);
        while let Some(chunk) = field.chunk().await? {
            file.write_all(&chunk).await.map_err(upload_failed)?;
        }
        self.file = Some(file);
        Ok(())
    }

    pub fn prepare(self) -> DomainResult<PreparedRestore> {
        let file = self.file.ok_or_else(missing_file)?;
        let turn = RESTORES.try_acquire().map_err(|_| restore_busy())?;
        Ok(PreparedRestore {
            file,
            _slot: self._slot,
            _turn: turn,
        })
    }
}

/// The upload has finished and this restore has exclusive access to the decoder.
pub struct PreparedRestore {
    file: File,
    _slot: UserSlot<'static>,
    _turn: SemaphorePermit<'static>,
}

pub fn restore_busy() -> DomainError {
    DomainError::business_rule(
        "Another restore is running. Try again later.",
        "RESTORE_BUSY",
    )
}

pub async fn restore_field(mut field: Field<'_>, limit: usize) -> Result<String, HttpError> {
    let name = field.name().unwrap_or_default().to_owned();
    let invalid = || DomainError::validation("The form field is invalid.").with_field(&name);
    let mut value = Vec::new();
    while let Some(chunk) = field.chunk().await? {
        if chunk.len() > limit - value.len() {
            return Err(invalid().into());
        }
        value.extend_from_slice(&chunk);
    }
    String::from_utf8(value).map_err(|_| invalid().into())
}

fn missing_file() -> DomainError {
    DomainError::validation("A field is missing.").with_field("file")
}

fn upload_failed(error: std::io::Error) -> DomainError {
    DomainError::internal("api.backup.upload.failed", error)
}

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
    let mut upload = RestoreUpload::try_begin(user).ok_or_else(|| {
        DomainError::business_rule("You already have an upload in progress.", "UPLOAD_BUSY")
    })?;
    let mut password = String::new();
    let mut replace = false;
    while let Some(field) = form.next_field().await? {
        match field.name() {
            Some("file") => upload.read(&state, field).await?,
            Some("password") => password = restore_field(field, MAX_RESTORE_PASSWORD_BYTES).await?,
            Some("replace") => replace = restore_field(field, MAX_REPLACE_BYTES).await? == "true",
            _ => {}
        }
    }
    session.check().await?;
    let restored = restore(
        &state,
        user,
        &password,
        upload.prepare()?,
        RestoreMode::Backup { replace },
    )
    .await?;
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
    mut prepared: PreparedRestore,
    mode: RestoreMode,
) -> DomainResult<Restored> {
    prepared.file.rewind().await.map_err(upload_failed)?;
    let mut bytes = Vec::new();
    prepared
        .file
        .read_to_end(&mut bytes)
        .await
        .map_err(upload_failed)?;
    state
        .services
        .backup
        .restore_with_mode(user, password, bytes, mode)
        .await
}
