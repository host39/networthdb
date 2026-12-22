use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use networthdb_contracts::{
    DetailsResponse, ErrorResponse, JobStatus, ListResponse, MailSource, MailSourceInput,
    MailSourceSettings, SaveMailSourceRequest, SyncJob, SyncReport,
};
use networthdb_core::domains::mail::entities::{self, SettingsDraft, SourceDraft, SourceSettings};
use networthdb_middleware::{Caller, HttpError, JsonBody, PathParams};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::{details, list};

const IMAPS_PORT: u16 = 993;

pub fn sources() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_sources, create_source))
        .routes(routes!(update_source, delete_source))
}

pub fn jobs() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(sync_account))
        .routes(routes!(list_jobs))
        .routes(routes!(get_job))
        .routes(routes!(cancel_job))
}

#[utoipa::path(
    get,
    path = "/sources",
    tag = "mail",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "Mail sources of the caller", body = ListResponse<MailSource>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_sources(
    State(state): State<AppState>,
    Caller(user): Caller,
) -> Result<Json<ListResponse<MailSource>>, HttpError> {
    let sources = state.services.sources.list(user).await?;
    Ok(list(sources.into_iter().map(source).collect()))
}

#[utoipa::path(
    post,
    path = "/sources",
    tag = "mail",
    security(("bearerAuth" = [])),
    request_body = SaveMailSourceRequest,
    responses(
        (status = CREATED, description = "Created", body = DetailsResponse<MailSource>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn create_source(
    State(state): State<AppState>,
    Caller(user): Caller,
    JsonBody(body): JsonBody<SaveMailSourceRequest>,
) -> Result<(StatusCode, Json<DetailsResponse<MailSource>>), HttpError> {
    let created = state.services.sources.create(user, draft(body)).await?;
    Ok((StatusCode::CREATED, details(source(created))))
}

#[utoipa::path(
    put,
    path = "/sources/{sourceId}",
    tag = "mail",
    security(("bearerAuth" = [])),
    params(("sourceId" = Uuid, Path)),
    request_body = SaveMailSourceRequest,
    responses(
        (status = OK, description = "Changed", body = DetailsResponse<MailSource>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn update_source(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(body): JsonBody<SaveMailSourceRequest>,
) -> Result<Json<DetailsResponse<MailSource>>, HttpError> {
    let sources = &state.services.sources;
    let updated = sources.update(user, id, draft(body)).await?;
    Ok(details(source(updated)))
}

#[utoipa::path(
    delete,
    path = "/sources/{sourceId}",
    tag = "mail",
    security(("bearerAuth" = [])),
    params(("sourceId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Deleted. Its statements stay"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_source(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.sources.delete(user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/statements/sync",
    tag = "mail",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    responses(
        (status = ACCEPTED, description = "A job looks for the account's statements in every mail source", body = DetailsResponse<SyncJob>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn sync_account(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
) -> Result<(StatusCode, Json<DetailsResponse<SyncJob>>), HttpError> {
    let started = state.services.sync.start(user, account).await?;
    state.jobs.wake();
    Ok((StatusCode::ACCEPTED, details(job(started))))
}

#[utoipa::path(
    get,
    path = "/jobs",
    tag = "mail",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "The newest 50 jobs of the caller", body = ListResponse<SyncJob>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn list_jobs(
    State(state): State<AppState>,
    Caller(user): Caller,
) -> Result<Json<ListResponse<SyncJob>>, HttpError> {
    let jobs = state.services.sync.jobs(user).await?;
    Ok(list(jobs.into_iter().map(job).collect()))
}

#[utoipa::path(
    get,
    path = "/jobs/{jobId}",
    tag = "mail",
    security(("bearerAuth" = [])),
    params(("jobId" = Uuid, Path)),
    responses(
        (status = OK, description = "How far the job is", body = DetailsResponse<SyncJob>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_job(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<SyncJob>>, HttpError> {
    Ok(details(job(state.services.sync.job(user, id).await?)))
}

#[utoipa::path(
    post,
    path = "/jobs/{jobId}/cancel",
    tag = "mail",
    security(("bearerAuth" = [])),
    params(("jobId" = Uuid, Path)),
    responses(
        (status = OK, description = "Stops after the mail it is reading. What it stored stays", body = DetailsResponse<SyncJob>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn cancel_job(
    State(state): State<AppState>,
    Caller(user): Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<SyncJob>>, HttpError> {
    Ok(details(job(state.services.sync.cancel(user, id).await?)))
}

fn draft(request: SaveMailSourceRequest) -> SourceDraft {
    SourceDraft {
        label: request.label,
        settings: match request.settings {
            MailSourceInput::Thunderbird { profile } => SettingsDraft::Thunderbird { profile },
            MailSourceInput::Imap {
                host,
                port,
                username,
                password,
                folder,
            } => SettingsDraft::Imap {
                host,
                port: port.unwrap_or(IMAPS_PORT),
                username,
                password,
                folder: folder.unwrap_or_default(),
            },
        },
    }
}

fn source(source: entities::MailSource) -> MailSource {
    MailSource {
        id: source.id,
        label: source.label,
        settings: match source.settings {
            SourceSettings::Thunderbird { profile } => MailSourceSettings::Thunderbird { profile },
            SourceSettings::Imap(settings) => MailSourceSettings::Imap {
                host: settings.host,
                port: settings.port,
                username: settings.username,
                folder: settings.folder,
            },
        },
        created_at: source.created_at,
        updated_at: source.updated_at,
    }
}

fn job(job: entities::SyncJob) -> SyncJob {
    let report = job.report;
    SyncJob {
        id: job.id,
        account_id: job.account_id,
        status: match job.status {
            entities::JobStatus::Queued => JobStatus::Queued,
            entities::JobStatus::Running => JobStatus::Running,
            entities::JobStatus::Completed => JobStatus::Completed,
            entities::JobStatus::Failed => JobStatus::Failed,
            entities::JobStatus::Cancelled => JobStatus::Cancelled,
        },
        report: SyncReport {
            found: report.found,
            read: report.read,
            matched: report.matched,
            stored: report.stored,
            known: report.known,
            other: report.other,
            skipped: report.skipped,
            warnings: report.warnings,
        },
        error: job.error,
        created_at: job.created_at,
        finished_at: job.finished_at,
    }
}
