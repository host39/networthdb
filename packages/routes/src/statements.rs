use axum::Json;
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderName, StatusCode};
use jiff::civil::Date;
use networthdb_contracts::{
    BalanceGap, BalanceStatus, CalendarYear, CoverageGap, CoverageSegment, DetailsResponse,
    ErrorResponse, ListResponse, MailedStatement, Statement, StatementFile, StatementOverview,
    SupportedBank, UploadOutcome, YearLayout,
};
use networthdb_core::DomainError;
use networthdb_core::domains::statements::entities::{self, FileFormat};
use networthdb_core::domains::statements::services::{self, StatementUpload};
use networthdb_core::domains::statements::{coverage, period};
use networthdb_middleware::{Caller, FormBody, HttpError, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::state::Books;
use crate::{details, list};

pub fn router() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(supported_banks))
        .routes(routes!(statement_overview, upload_statement))
        .routes(routes!(download_file, delete_file))
        .routes(routes!(sync_statement))
        .routes(routes!(delete_statement))
}

pub fn review() -> OpenApiRouter<Books> {
    OpenApiRouter::new()
        .routes(routes!(pending_mail))
        .routes(routes!(approve_mail, discard_mail))
}

#[derive(ToSchema)]
#[serde(rename_all = "camelCase")]
#[expect(dead_code, reason = "only documents the form")]
struct UploadForm {
    /// A PDF, CSV or XLSX file of a bank, a ZIP archive of them, or a CSV file with
    /// `Date,Description,Ref,Credited,Debited`.
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    /// `2024-06`, `2024` or `FY24-2025`; only needed when the file does not say it.
    period: Option<String>,
    opening_balance: Option<i64>,
    closing_balance: Option<i64>,
    /// Comma-separated months (`YYYY-MM`) approved for replacement despite having no annual rows.
    replace_empty_months: Option<String>,
}

#[utoipa::path(
    get,
    path = "/accounts/banks",
    tag = "statements",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "Banks whose statements can be read", body = ListResponse<SupportedBank>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn supported_banks(
    State(state): State<Books>,
    _: Caller,
) -> Json<ListResponse<SupportedBank>> {
    let banks = state.services.statements.banks().into_iter();
    list(
        banks
            .map(|bank| SupportedBank {
                bank: bank.bank.to_owned(),
                variants: bank.variants.into_iter().map(str::to_owned).collect(),
            })
            .collect(),
    )
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}/statements",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    responses(
        (status = OK, description = "Statements of the account and what they cover", body = DetailsResponse<StatementOverview>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn statement_overview(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<StatementOverview>>, HttpError> {
    let overview = state.services.statements.overview(user, account).await?;
    Ok(details(overview_contract(overview)))
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/statements",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    request_body(content = UploadForm, content_type = "multipart/form-data"),
    responses(
        (status = CREATED, description = "Stored, with one entry for each statement", body = ListResponse<UploadOutcome>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn upload_statement(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
    form: FormBody,
) -> Result<(StatusCode, Json<ListResponse<UploadOutcome>>), HttpError> {
    let upload = read_upload(form).await?;
    let statements = &state.services.statements;
    let outcomes = statements.upload(user, account, upload).await?;
    let outcomes = outcomes.into_iter().map(outcome_contract).collect();
    Ok((StatusCode::CREATED, list(outcomes)))
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}/statements/{statementId}/files/{format}",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), ("statementId" = Uuid, Path), ("format" = String, Path)),
    responses(
        (status = OK, description = "The file"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn download_file(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id, format)): PathParams<(Uuid, Uuid, String)>,
) -> Result<([(HeaderName, String); 2], Vec<u8>), HttpError> {
    let format: FileFormat = format
        .parse()
        .map_err(|_| DomainError::validation("Format is invalid.").with_field("format"))?;
    let statements = &state.services.statements;
    let (statement, content) = statements.download(user, account, id, format).await?;
    let file_name = format.file_name(statement.period);
    let headers = [
        (CONTENT_TYPE, format.content_type().to_owned()),
        (
            CONTENT_DISPOSITION,
            format!("attachment; filename=\"{file_name}\""),
        ),
    ];
    Ok((headers, content))
}

#[utoipa::path(
    delete,
    path = "/accounts/{accountId}/statements/{statementId}/files/{format}",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(
        ("accountId" = Uuid, Path), ("statementId" = Uuid, Path), ("format" = String, Path),
        ("replaceEmptyMonths" = Option<String>, Query, description = "Comma-separated approved months")
    ),
    responses(
        (status = NO_CONTENT, description = "Removed and the ledger updated from available files"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_file(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id, format)): PathParams<(Uuid, Uuid, String)>,
    QueryParams(query): QueryParams<SyncStatement>,
) -> Result<StatusCode, HttpError> {
    let format = format
        .parse()
        .map_err(|_| DomainError::validation("Format is invalid.").with_field("format"))?;
    let months = approved_months(query.replace_empty_months.as_deref().unwrap_or_default())?;
    state
        .services
        .statements
        .delete_file(user, account, id, format, &months)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/statements/{statementId}/sync",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(
        ("accountId" = Uuid, Path),
        ("statementId" = Uuid, Path),
        ("replaceEmptyMonths" = Option<String>, Query, description = "Comma-separated approved months")
    ),
    responses(
        (status = OK, description = "Its transactions read again, in place of those it brought before", body = DetailsResponse<UploadOutcome>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn sync_statement(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id)): PathParams<(Uuid, Uuid)>,
    QueryParams(query): QueryParams<SyncStatement>,
) -> Result<Json<DetailsResponse<UploadOutcome>>, HttpError> {
    let months = approved_months(query.replace_empty_months.as_deref().unwrap_or_default())?;
    let outcome = state
        .services
        .statements
        .sync(user, account, id, &months)
        .await?;
    Ok(details(outcome_contract(outcome)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncStatement {
    replace_empty_months: Option<String>,
}

#[utoipa::path(
    delete,
    path = "/accounts/{accountId}/statements/{statementId}",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), ("statementId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Removed and its affected months restored"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn delete_statement(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, id)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    state.services.statements.delete(user, account, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/accounts/{accountId}/statements/mail",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path)),
    responses(
        (status = OK, description = "Mail attachments waiting for review", body = ListResponse<MailedStatement>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn pending_mail(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams(account): PathParams<Uuid>,
) -> Result<Json<ListResponse<MailedStatement>>, HttpError> {
    let pending = state
        .services
        .statements
        .pending_mail(user, account)
        .await?;
    Ok(list(
        pending
            .into_iter()
            .map(|mail| MailedStatement {
                id: mail.id,
                name: mail.name,
                sender: mail.sender,
                sent: mail.sent,
            })
            .collect(),
    ))
}

#[utoipa::path(
    post,
    path = "/accounts/{accountId}/statements/mail/{mailId}",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(
        ("accountId" = Uuid, Path),
        ("mailId" = Uuid, Path),
        ("replaceEmptyMonths" = Option<String>, Query, description = "Comma-separated approved months")
    ),
    responses(
        (status = OK, description = "Accepted and uploaded", body = ListResponse<UploadOutcome>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn approve_mail(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, mail)): PathParams<(Uuid, Uuid)>,
    QueryParams(query): QueryParams<SyncStatement>,
) -> Result<Json<ListResponse<UploadOutcome>>, HttpError> {
    let months = approved_months(query.replace_empty_months.as_deref().unwrap_or_default())?;
    let answers = state
        .services
        .statements
        .approve_mail(user, account, mail, &months)
        .await?;
    Ok(list(answers.into_iter().map(outcome_contract).collect()))
}

#[utoipa::path(
    delete,
    path = "/accounts/{accountId}/statements/mail/{mailId}",
    tag = "statements",
    security(("bearerAuth" = [])),
    params(("accountId" = Uuid, Path), ("mailId" = Uuid, Path)),
    responses(
        (status = NO_CONTENT, description = "Removed from review"),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn discard_mail(
    State(state): State<Books>,
    Caller(user): Caller,
    PathParams((account, mail)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    state
        .services
        .statements
        .discard_mail(user, account, mail)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn read_upload(FormBody(mut form): FormBody) -> Result<StatementUpload, HttpError> {
    let mut file = None;
    let mut period = None;
    let mut opening_balance = None;
    let mut closing_balance = None;
    let mut replace_empty_months = Vec::new();
    while let Some(field) = form.next_field().await? {
        match field.name() {
            Some("file") => {
                let name = field.file_name().unwrap_or_default().to_owned();
                file = Some((name, field.bytes().await?.to_vec()));
            }
            Some("period") => {
                period = Some(field.text().await?).filter(|text| !text.trim().is_empty());
            }
            Some("openingBalance") => {
                opening_balance = balance(&field.text().await?, "openingBalance")?;
            }
            Some("closingBalance") => {
                closing_balance = balance(&field.text().await?, "closingBalance")?;
            }
            Some("replaceEmptyMonths") => {
                replace_empty_months = approved_months(&field.text().await?)?;
            }
            _ => {}
        }
    }
    let (file_name, content) =
        file.ok_or_else(|| DomainError::validation("A field is missing.").with_field("file"))?;
    Ok(StatementUpload {
        file_name,
        content,
        period,
        opening_balance,
        closing_balance,
        replace_empty_months,
    })
}

fn approved_months(text: &str) -> Result<Vec<Date>, DomainError> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    text.split(',')
        .map(|value| match value.parse() {
            Ok(period::Period::Month(month)) => Ok(month),
            _ => Err(
                DomainError::validation("A replacement month must look like 2024-06.")
                    .with_field("replaceEmptyMonths"),
            ),
        })
        .collect()
}

/// An amount in minor units. Browsers send an empty field for one left blank.
fn balance(value: &str, field: &str) -> Result<Option<i64>, DomainError> {
    match value.trim() {
        "" => Ok(None),
        value => value
            .parse()
            .map(Some)
            .map_err(|_| DomainError::validation("Balance is invalid.").with_field(field)),
    }
}

fn overview_contract(overview: services::StatementOverview) -> StatementOverview {
    let coverage = overview.coverage;
    StatementOverview {
        from: overview.calendar.from,
        to: overview.calendar.to,
        layout: match overview.layout {
            period::YearLayout::Calendar => YearLayout::Calendar,
            period::YearLayout::Fiscal => YearLayout::Fiscal,
        },
        years: overview
            .years
            .into_iter()
            .map(|year| CalendarYear {
                year: year.year.to_string(),
                months: year.months,
            })
            .collect(),
        statements: overview.statements.into_iter().map(contract).collect(),
        segments: coverage
            .segments
            .into_iter()
            .map(|segment| CoverageSegment {
                from: segment.range.from,
                to: segment.range.to,
                approximate: segment.approximate,
            })
            .collect(),
        gaps: coverage
            .gaps
            .into_iter()
            .map(|gap| CoverageGap {
                from: gap.range.from,
                to: gap.range.to,
                balances_match: gap.balances_match,
            })
            .collect(),
        covered_months: coverage.months,
        balance_gaps: coverage
            .balance_gaps
            .into_iter()
            .map(|gap| BalanceGap {
                month: gap.month,
                status: match gap.status {
                    coverage::BalanceStatus::Matched => BalanceStatus::Matched,
                    coverage::BalanceStatus::Mismatched => BalanceStatus::Mismatched,
                    coverage::BalanceStatus::Discontinuity => BalanceStatus::Discontinuity,
                },
            })
            .collect(),
    }
}

fn outcome_contract(outcome: services::UploadOutcome) -> UploadOutcome {
    UploadOutcome {
        statement: contract(outcome.statement),
        transactions: outcome.transactions.map(|count| count as u64),
    }
}

fn contract(statement: entities::Statement) -> Statement {
    Statement {
        id: statement.id,
        period: statement.period.to_string(),
        from: statement.range.from,
        to: statement.range.to,
        approximate: statement.approximate,
        annual_months: statement.annual_months,
        opening_balance: statement.opening_balance,
        closing_balance: statement.closing_balance,
        transactions_synced: statement.transactions_synced,
        import_id: statement.import_id,
        files: statement
            .files
            .into_iter()
            .map(|file| StatementFile {
                format: file.format.to_string(),
                size: file.size,
            })
            .collect(),
    }
}
