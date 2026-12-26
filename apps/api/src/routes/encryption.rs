//! Accounts with end-to-end encryption (docs/adr/015-end-to-end-encryption.md): the records that
//! the server cannot read, the way between them and the plaintext, and the gate in front of all
//! other routes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use axum::{Extension, Json};
use networthdb_contracts::{
    DetailsResponse, EncryptionPhase, EncryptionStatus, ErrorResponse, ListResponse, PlainSources,
    SealedRecord, WriteSealedRequest, WrittenSealed,
};
use networthdb_core::domains::backup::services::RestoreMode;
use networthdb_core::domains::encryption::entities::{Phase, SealedChange, SealedFile};
use networthdb_core::domains::encryption::services::EncryptionService;
use networthdb_core::domains::mail::entities::MailSource;
use networthdb_core::{DomainError, DomainResult, UserId};
use networthdb_middleware::{
    Caller, FormBody, HttpError, JsonBody, PathParams, QueryParams, REQUEST_TIMEOUT, Session,
    deadline,
};
use networthdb_routes::{
    Books, MAX_BACKUP_BYTES, MAX_BODY_BYTES, MAX_RESTORE_PASSWORD_BYTES, RESTORE_TIMEOUT,
    RestoreUpload, restore, restore_busy, restore_field,
};
use rsauth::contracts::DisableVaultRequest;
use rsauth::{AuthUser, Refusal, RsAuth, VaultService, admit, base64url};
use serde::Deserialize;
use tokio::sync::RwLock;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

/// The key id of a file, in requests and answers.
const KEY_ID: HeaderName = HeaderName::from_static("x-key-id");
/// What RSAuth's own route does, without the look at what is still sealed with the key.
const RAW_DISABLE: &str = "/auth/vault/disable";
/// Under `/api/v1/backup`, the only route with this name.
const EXPORT: &str = "/export";
const MAX_SOURCES_FORM_BYTES: usize = 128 * 1024;
const MAX_VERSION_FORM_BYTES: usize = 20;

#[derive(Clone)]
pub struct Encryption {
    pub books: Books,
    pub service: EncryptionService,
    pub vault: Arc<VaultService>,
    /// Requests that use plaintext, so that sealing waits for those under way.
    pub turns: Turns,
}

#[derive(Clone, Default)]
pub struct Turns(Arc<Mutex<HashMap<UserId, Arc<RwLock<()>>>>>);

impl Turns {
    fn of(&self, user: UserId) -> Arc<RwLock<()>> {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(turns.entry(user).or_default())
    }
}

impl Encryption {
    /// The id of the account's key.
    async fn kid(&self, user: UserId) -> Result<Option<String>, HttpError> {
        let status = self.vault.status(rsauth_id(user)).await?;
        Ok(status.map(|status| status.kid.as_str().to_owned()))
    }

    /// Refuses a record that is not sealed with the account's key.
    async fn admit(&self, user: UserId, kids: &[&str]) -> Result<(), HttpError> {
        let status = self.vault.status(rsauth_id(user)).await?;
        for kid in kids {
            admit(status.as_ref(), Some(kid)).map_err(refused)?;
        }
        Ok(())
    }
}

fn rsauth_id(user: UserId) -> rsauth::UserId {
    user.uuid().into()
}

fn refused(refusal: Refusal) -> DomainError {
    DomainError::business_rule(refusal.to_string(), refusal.code())
}

/// Stands behind the guard of every route with plaintext and refuses encrypted accounts.
pub async fn plaintext_only(
    State(encryption): State<Encryption>,
    Caller(user): Caller,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    let turn = encryption.turns.of(user);
    let _turn = turn.read().await;
    if encryption.kid(user).await?.is_some() {
        let state = encryption.service.state(user).await?;
        let is_sealing = state.is_some_and(|state| state.phase == Phase::Sealing);
        // How an app gets the records that it seals.
        if !(is_sealing && request.uri().path() == EXPORT) {
            return Err(refused(Refusal::Plaintext).into());
        }
    }
    Ok(next.run(request).await)
}

/// Refuses RSAuth's own route, which would delete a key that is still needed. Asking whether it
/// would is fine.
pub async fn no_raw_disable(request: Request, next: Next) -> Result<Response, HttpError> {
    if request.method() == Method::POST && request.uri().path() == RAW_DISABLE {
        return Err(DomainError::business_rule(
            "Turn encryption off in the app for Linux or Android.",
            "ENCRYPTION_IN_USE",
        )
        .into());
    }
    Ok(next.run(request).await)
}

/// For the person alone, under `/encryption`. A guard reads the body, so a larger limit goes around
/// it.
pub fn router(auth: &RsAuth, encryption: Encryption) -> OpenApiRouter {
    let usual = OpenApiRouter::new()
        .routes(routes!(status))
        .routes(routes!(records, write_records))
        .routes(routes!(file, put_file, delete_file))
        .routes(routes!(disable))
        .route_layer(auth.guard())
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES * 2))
        .layer(from_fn_with_state(REQUEST_TIMEOUT, deadline));
    let whole = OpenApiRouter::new()
        .routes(routes!(seal, cancel_seal))
        .routes(routes!(finish_seal))
        .route_layer(auth.guard())
        .merge(
            OpenApiRouter::new()
                .routes(routes!(open, cancel_open))
                .route_layer(Extension(Arc::clone(auth.service())))
                .route_layer(auth.guard().stream())
                .layer(DefaultBodyLimit::max(MAX_BACKUP_BYTES)),
        )
        .layer(from_fn_with_state(RESTORE_TIMEOUT, deadline));
    usual.merge(whole).with_state(encryption)
}

#[utoipa::path(
    get,
    path = "/",
    tag = "encryption",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "Whether and how far the account is encrypted", body = DetailsResponse<EncryptionStatus>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn status(
    State(state): State<Encryption>,
    Caller(user): Caller,
) -> Result<Json<DetailsResponse<EncryptionStatus>>, HttpError> {
    // Read the vault first so a newly created vault cannot be paired with the old
    // opened row. Deleting the old vault removes that row in the same transaction.
    let kid = state.kid(user).await?;
    let sealed = state.service.state(user).await?;
    Ok(Json(DetailsResponse {
        data: EncryptionStatus {
            kid,
            phase: sealed.map(|sealed| match sealed.phase {
                Phase::Sealing => EncryptionPhase::Sealing,
                Phase::Sealed => EncryptionPhase::Sealed,
                Phase::Opening => EncryptionPhase::Opening,
                Phase::Opened => EncryptionPhase::Opened,
            }),
            version: sealed.map_or(0, |sealed| sealed.version),
        },
    }))
}

#[derive(Deserialize, IntoParams)]
struct AfterQuery {
    /// Only records with a higher version.
    after: i64,
}

#[utoipa::path(
    get,
    path = "/records",
    tag = "encryption",
    security(("bearerAuth" = [])),
    params(AfterQuery),
    responses(
        (status = OK, description = "The next 2000 encrypted records by version, deleted ones included. Fewer are the last ones", body = ListResponse<SealedRecord>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn records(
    State(state): State<Encryption>,
    Caller(user): Caller,
    QueryParams(query): QueryParams<AfterQuery>,
) -> Result<Json<ListResponse<SealedRecord>>, HttpError> {
    let records = state.service.records(user, query.after).await?;
    let items: Vec<_> = records
        .into_iter()
        .map(|record| SealedRecord {
            version: record.version,
            kind: record.kind,
            id: record.id.to_string(),
            kid: record.kid,
            sealed: base64url::encode(&record.sealed),
        })
        .collect();
    let total = items.len() as u64;
    Ok(Json(ListResponse { items, total }))
}

#[utoipa::path(
    post,
    path = "/records",
    tag = "encryption",
    security(("bearerAuth" = [])),
    request_body = WriteSealedRequest,
    responses(
        (status = OK, description = "What became of each change", body = DetailsResponse<WrittenSealed>),
        (status = "4XX", description = "Refused as a whole: plaintext, another key, or encryption is off", body = ErrorResponse)
    )
)]
async fn write_records(
    State(state): State<Encryption>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<WriteSealedRequest>,
) -> Result<Json<DetailsResponse<WrittenSealed>>, HttpError> {
    let mut kids: Vec<&str> = body.changes.iter().map(|item| item.kid.as_str()).collect();
    kids.sort_unstable();
    kids.dedup();
    state.admit(user, &kids).await?;
    let changes = body.changes.into_iter().map(|change| {
        let id = Uuid::parse_str(&change.id).ok();
        let sealed = base64url::decode(&change.sealed);
        let (id, sealed) = id.zip(sealed).ok_or_else(malformed)?;
        Ok(SealedChange {
            base: change.base,
            kind: change.kind,
            id,
            kid: change.kid,
            sealed,
        })
    });
    let changes = changes.collect::<DomainResult<Vec<_>>>()?;
    let versions = state.service.write(user, &changes).await?;
    Ok(Json(DetailsResponse {
        data: WrittenSealed { versions },
    }))
}

fn malformed() -> DomainError {
    DomainError::validation("A record is malformed.")
}

#[utoipa::path(
    get,
    path = "/files/{id}",
    tag = "encryption",
    security(("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "File id")),
    responses(
        (status = OK, description = "The encrypted file, with the id of its key in `x-key-id`", content_type = "application/octet-stream"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn file(
    State(state): State<Encryption>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<([(HeaderName, String); 1], Vec<u8>), HttpError> {
    let file = state.service.file(user, id).await?;
    Ok(([(KEY_ID, file.kid)], file.sealed))
}

#[utoipa::path(
    put,
    path = "/files/{id}",
    tag = "encryption",
    security(("bearerAuth" = [])),
    params(
        ("id" = Uuid, Path, description = "File id"),
        ("x-key-id" = String, Header, description = "The key it is encrypted with")
    ),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses(
        (status = NO_CONTENT, description = "Stored"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn put_file(
    State(state): State<Encryption>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Result<StatusCode, HttpError> {
    let kid = headers.get(KEY_ID).map(HeaderValue::to_str);
    let kid = kid
        .and_then(Result::ok)
        .ok_or_else(|| refused(Refusal::Plaintext))?;
    state.admit(user, &[kid]).await?;
    let file = SealedFile {
        kid: kid.to_owned(),
        sealed: body.into(),
    };
    state.service.put_file(user, id, &file).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/files/{id}",
    tag = "encryption",
    security(("bearerAuth" = [])),
    params(("id" = Uuid, Path, description = "File id")),
    responses(
        (status = NO_CONTENT, description = "Deleted, or not there"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_file(
    State(state): State<Encryption>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.service.delete_file(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/seal",
    tag = "encryption",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "The plaintext no longer changes. Export it, write it back encrypted, then finish", body = DetailsResponse<PlainSources>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn seal(
    State(state): State<Encryption>,
    Caller(user): Caller,
) -> Result<Json<DetailsResponse<PlainSources>>, HttpError> {
    // Wait for ongoing plaintext requests and serialize with vault deletion.
    let _turn = state.turns.of(user).write_owned().await;
    if state.kid(user).await?.is_none() {
        return Err(refused(Refusal::Off).into());
    }
    let sources = state.service.seal(user).await?;
    let sources = sources.iter().map(serde_json::to_value);
    let sources = sources
        .collect::<Result<_, _>>()
        .map_err(|error| DomainError::internal("api.encryption.sources.failed", error))?;
    Ok(Json(DetailsResponse {
        data: PlainSources { sources },
    }))
}

#[utoipa::path(
    delete,
    path = "/seal",
    tag = "encryption",
    security(("bearerAuth" = [])),
    responses(
        (status = NO_CONTENT, description = "The encrypted records are gone, and the plaintext is as before"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn cancel_seal(
    State(state): State<Encryption>,
    Caller(user): Caller,
) -> Result<StatusCode, HttpError> {
    state.service.cancel_seal(user).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/seal/finish",
    tag = "encryption",
    security(("bearerAuth" = [])),
    responses(
        (status = NO_CONTENT, description = "Every record is encrypted, and the plaintext is deleted"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn finish_seal(
    State(state): State<Encryption>,
    Caller(user): Caller,
) -> Result<StatusCode, HttpError> {
    state.service.finish_seal(user).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only documents the form")]
struct OpenForm {
    /// The version of the last change that the app knows.
    version: i64,
    /// The password of the backup.
    password: String,
    /// `PlainSources` as JSON.
    sources: String,
    /// A backup with all records.
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[utoipa::path(
    post,
    path = "/open",
    tag = "encryption",
    security(("bearerAuth" = [])),
    request_body(content = OpenForm, content_type = "multipart/form-data"),
    responses(
        (status = NO_CONTENT, description = "The plaintext is back, and the encrypted records are deleted"),
        (status = "4XX", description = "Refused. The account is still encrypted", body = ErrorResponse)
    )
)]
async fn open(
    State(state): State<Encryption>,
    Caller(user): Caller,
    session: Session,
    FormBody(mut form): FormBody,
) -> Result<StatusCode, HttpError> {
    let (mut version, mut password, mut sources) = (None, String::new(), None);
    let mut upload = RestoreUpload::try_begin(user).ok_or_else(restore_busy)?;
    while let Some(field) = form.next_field().await? {
        match field.name() {
            Some("version") => {
                version = restore_field(field, MAX_VERSION_FORM_BYTES)
                    .await?
                    .parse()
                    .ok()
            }
            Some("password") => password = restore_field(field, MAX_RESTORE_PASSWORD_BYTES).await?,
            Some("sources") => {
                sources =
                    serde_json::from_str(&restore_field(field, MAX_SOURCES_FORM_BYTES).await?).ok();
            }
            Some("file") => upload.read(&state.books, field).await?,
            _ => {}
        }
    }
    session.check().await?;
    let missing = || DomainError::validation("A field is missing.");
    let sources: PlainSources = sources.ok_or_else(missing)?;
    let sources = sources.sources.into_iter().map(serde_json::from_value);
    let sources: Vec<MailSource> = sources.collect::<Result<_, _>>().map_err(|_| malformed())?;
    let version = version.ok_or_else(missing)?;
    // On its own, so that a lost connection does not stop it between two steps.
    let task = tokio::spawn(async move {
        // An app that lost the connection may ask again while the first request still runs.
        let _turn = state.turns.of(user).write_owned().await;
        let prepared = upload.prepare()?;
        state.service.open(user, version).await?;
        let opened = async {
            restore(
                &state.books,
                user,
                &password,
                prepared,
                RestoreMode::OpenEncrypted,
            )
            .await?;
            state.service.finish_open(user, sources).await
        };
        let opened = opened.await;
        if opened.is_err() {
            state.service.cancel_open(user).await?;
        }
        opened
    });
    let opened = task.await;
    opened.map_err(|error| DomainError::internal("api.encryption.open.failed", error))??;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/open",
    tag = "encryption",
    security(("bearerAuth" = [])),
    responses(
        (status = NO_CONTENT, description = "The plaintext is gone again, and the account is encrypted"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn cancel_open(
    State(state): State<Encryption>,
    Caller(user): Caller,
) -> Result<StatusCode, HttpError> {
    let _turn = state.turns.of(user).write_owned().await;
    state.service.cancel_open(user).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes the key, once nothing is encrypted with it. RSAuth's own route is closed.
#[utoipa::path(
    post,
    path = "/disable",
    tag = "encryption",
    security(("bearerAuth" = [])),
    request_body = DisableVaultRequest,
    responses(
        (status = NO_CONTENT, description = "Encryption is off"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn disable(
    State(state): State<Encryption>,
    user: AuthUser,
    JsonBody(body): JsonBody<DisableVaultRequest>,
) -> Result<StatusCode, HttpError> {
    let owner = UserId::new(user.user_id.as_uuid());
    // Once accepted, keep the turn even if the request or its deadline drops the handler.
    tokio::spawn(async move {
        let _turn = state.turns.of(owner).write_owned().await;
        state.service.check_disable(owner).await?;
        state
            .vault
            .disable(&user, body.epoch, &body.proof, &body.retired_seal)
            .await?;
        Ok::<(), HttpError>(())
    })
    .await
    .map_err(|error| DomainError::internal("api.encryption.disable.failed", error))??;
    Ok(StatusCode::NO_CONTENT)
}
