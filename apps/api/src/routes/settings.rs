use axum::Json;
use axum::extract::State;
use networthdb_contracts::{DetailsResponse, ErrorResponse};
use networthdb_middleware::{Caller, HttpError, JsonBody};
use serde_json::{Map, Value};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::details;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_settings, put_settings))
}

#[utoipa::path(
    get,
    path = "/settings",
    tag = "settings",
    security(("bearerAuth" = [])),
    responses(
        (status = OK, description = "What the client apps stored, or `{}`", body = DetailsResponse<Object>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn get_settings(
    State(state): State<AppState>,
    Caller(user): Caller,
) -> Result<Json<DetailsResponse<Map<String, Value>>>, HttpError> {
    Ok(details(state.services.settings.get(user).await?))
}

#[utoipa::path(
    put,
    path = "/settings",
    tag = "settings",
    security(("bearerAuth" = [])),
    request_body= Object,
    responses(
        (status = OK, description = "Replaced", body = DetailsResponse<Object>),
        (status = "4XX", description = "Refused", body = ErrorResponse)
    )
)]
async fn put_settings(
    State(state): State<AppState>,
    Caller(user): Caller,
    JsonBody(settings): JsonBody<Map<String, Value>>,
) -> Result<Json<DetailsResponse<Map<String, Value>>>, HttpError> {
    state.services.settings.put(user, &settings).await?;
    Ok(details(settings))
}
