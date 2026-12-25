//! `/device`: what the window asks the app itself.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{FromRequestParts, Query, State as Shared};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, Request, Response, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use http_body_util::BodyExt;
use networthdb_contracts::{
    ConnectRequest, DetailsResponse, DeviceEncryption, DeviceEncryptionState, DeviceProgram,
    DeviceStatus, NewKeyRequest, RecoveryKeyResponse, SetProgramRequest, UnlockRequest,
};
use networthdb_core::DomainError;
use networthdb_middleware::{JsonBody, PathParams};
use rsauth::vault::{OsRandom, RecoveryKey};
use serde::Deserialize;
use url::Url;

use crate::State;
use crate::error::DeviceError;
use crate::profile::Profile;

/// Answered here when the server cannot be reached.
const PERSON: &str = "/api/auth/me";
/// Signing out also deletes what the device has of the account.
const LOGOUT: &str = "/api/auth/logout";
/// These have the name of the person.
const SIGN_IN: [&str; 2] = [
    "/api/auth/opaque/login/start",
    "/api/auth/opaque/register/start",
];

#[derive(Deserialize)]
struct Login {
    username: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Leave {
    #[serde(default)]
    discard_local_changes: bool,
}

pub fn router() -> Router<Arc<State>> {
    Router::new()
        .route("/", get(status).put(connect).delete(disconnect))
        .route(
            "/encryption",
            get(encryption).post(turn_on).delete(turn_off),
        )
        .route("/encryption/recovery-key", post(recovery_key))
        .route("/encryption/key", put(replace_key))
        .route("/encryption/unlock", post(unlock))
        .route("/encryption/unlock/approve-key", post(approve_key))
        .route("/encryption/reload-books", post(reload_books))
        .route("/encryption/take-over", post(take_over))
        .route("/encryption/stay-on", post(stay_on))
        .route("/encryption/believe-off", post(believe_off))
        .route(
            "/encryption/program",
            get(program).put(set_program).delete(remove_program),
        )
        .route("/encryption/ways", put(add_way))
        .route("/encryption/ways/{id}", delete(remove_way))
}

async fn status(Shared(state): Shared<Arc<State>>) -> Json<DetailsResponse<DeviceStatus>> {
    let profile = state.profile.read().await;
    Json(DetailsResponse {
        data: DeviceStatus {
            server: profile.server.as_ref().map(address),
        },
    })
}

/// Remembers the server, once it answers as one.
async fn connect(
    Shared(state): Shared<Arc<State>>,
    JsonBody(body): JsonBody<ConnectRequest>,
) -> Result<StatusCode, DeviceError> {
    let server = parse_address(&body.server)?;
    let request = Request::get("/health").body(Bytes::new());
    let request = request.map_err(|error| DomainError::internal("device.connect.failed", error))?;
    let health = state.remote.send(&server, request).await?;
    if !health.status().is_success() {
        return Err(
            DomainError::validation("No NetworthDB server answers there.")
                .with_field("server")
                .into(),
        );
    }
    let changes_server = state
        .profile
        .read()
        .await
        .server
        .as_ref()
        .is_some_and(|current| current != &server);
    if changes_server {
        state.encryption.sign_out(true, false).await?;
    }
    state
        .remember(Profile {
            server: Some(server),
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn disconnect(
    Shared(state): Shared<Arc<State>>,
    Query(leave): Query<Leave>,
) -> Result<StatusCode, DeviceError> {
    state
        .encryption
        .sign_out(true, leave.discard_local_changes)
        .await?;
    state.remember(Profile::default()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The server and the session of a request of the window.
struct Session {
    server: Url,
    token: HeaderValue,
}

impl FromRequestParts<Arc<State>> for Session {
    type Rejection = DeviceError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<State>,
    ) -> Result<Self, DeviceError> {
        let server = state.profile.read().await.server.clone();
        let token = parts.headers.get(AUTHORIZATION).cloned();
        Ok(Self {
            server: server.ok_or(DeviceError::NoServer)?,
            token: token.ok_or(DeviceError::SignedOut)?,
        })
    }
}

type Done = Result<StatusCode, DeviceError>;

async fn encryption(
    Shared(state): Shared<Arc<State>>,
    session: Session,
) -> Result<Json<DetailsResponse<DeviceEncryption>>, DeviceError> {
    let encryption = &state.encryption;
    let mut data = encryption.status(&session.server, &session.token).await?;
    let has_key = !matches!(data.state, DeviceEncryptionState::Off);
    if has_key {
        // Without the server the account still opens.
        let ways = encryption.ways(&session.server, &session.token).await;
        data.ways = ways.unwrap_or_default();
    }
    Ok(Json(DetailsResponse { data }))
}

async fn recovery_key() -> Json<DetailsResponse<RecoveryKeyResponse>> {
    let recovery_key = RecoveryKey::generate(&mut OsRandom).format();
    Json(DetailsResponse {
        data: RecoveryKeyResponse { recovery_key },
    })
}

async fn turn_on(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    JsonBody(body): JsonBody<NewKeyRequest>,
) -> Done {
    let encryption = &state.encryption;
    encryption
        .turn_on(&session.server, &session.token, body)
        .await?;
    Ok(StatusCode::ACCEPTED)
}

async fn turn_off(Shared(state): Shared<Arc<State>>, session: Session) -> Done {
    let encryption = &state.encryption;
    encryption.turn_off(&session.server, &session.token).await?;
    Ok(StatusCode::ACCEPTED)
}

async fn replace_key(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    JsonBody(body): JsonBody<NewKeyRequest>,
) -> Done {
    let encryption = &state.encryption;
    encryption
        .replace_key(&session.server, &session.token, body)
        .await?;
    Ok(StatusCode::ACCEPTED)
}

async fn unlock(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    JsonBody(body): JsonBody<UnlockRequest>,
) -> Done {
    let encryption = &state.encryption;
    encryption
        .unlock(&session.server, &session.token, body, false)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn approve_key(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    JsonBody(body): JsonBody<UnlockRequest>,
) -> Done {
    state
        .encryption
        .unlock(&session.server, &session.token, body, true)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reload_books(Shared(state): Shared<Arc<State>>, session: Session) -> Done {
    state
        .encryption
        .reload_books(&session.server, &session.token)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn take_over(Shared(state): Shared<Arc<State>>, session: Session) -> Done {
    let encryption = &state.encryption;
    encryption
        .take_over(&session.server, &session.token)
        .await?;
    Ok(StatusCode::ACCEPTED)
}

async fn stay_on(Shared(state): Shared<Arc<State>>, session: Session) -> Done {
    let encryption = &state.encryption;
    encryption.stay_on(&session.server, &session.token).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn believe_off(Shared(state): Shared<Arc<State>>, session: Session) -> Done {
    let encryption = &state.encryption;
    encryption
        .believe_off(&session.server, &session.token)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn program(
    Shared(state): Shared<Arc<State>>,
    session: Session,
) -> Result<Json<DetailsResponse<Option<DeviceProgram>>>, DeviceError> {
    let encryption = &state.encryption;
    let data = encryption.program(&session.server, &session.token).await?;
    Ok(Json(DetailsResponse { data }))
}

async fn set_program(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    JsonBody(body): JsonBody<SetProgramRequest>,
) -> Done {
    let encryption = &state.encryption;
    encryption
        .set_program(&session.server, &session.token, Some(body.access))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_program(Shared(state): Shared<Arc<State>>, session: Session) -> Done {
    let encryption = &state.encryption;
    encryption
        .set_program(&session.server, &session.token, None)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_way(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    JsonBody(body): JsonBody<UnlockRequest>,
) -> Done {
    let encryption = &state.encryption;
    encryption
        .add_way(&session.server, &session.token, body)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_way(
    Shared(state): Shared<Arc<State>>,
    session: Session,
    PathParams(id): PathParams<String>,
) -> Done {
    let encryption = &state.encryption;
    encryption
        .remove_way(&session.server, &session.token, &id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

impl State {
    /// Answers a request that is not for the app itself.
    pub async fn answer(&self, request: Request<Bytes>) -> Response<Body> {
        let answer = self.try_answer(request).await;
        answer.unwrap_or_else(IntoResponse::into_response)
    }

    async fn try_answer(&self, mut request: Request<Bytes>) -> Result<Response<Body>, DeviceError> {
        let server = self.profile.read().await.server.clone();
        let server = server.ok_or(DeviceError::NoServer)?;
        let path = request.uri().path().to_owned();
        if path == LOGOUT && request.method() == Method::POST {
            let discard = request.uri().query() == Some("discardLocalChanges=true");
            self.encryption.sign_out(false, discard).await?;
            *request.uri_mut() = Uri::from_static(LOGOUT);
            let _ = self.remote.send(&server, request).await;
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
        let is_books = path.starts_with("/api/v1/") && !path.starts_with("/api/v1/encryption");
        let request = if is_books {
            match self.encryption.handle(&server, request).await? {
                Ok(response) => return Ok(response),
                Err(request) => request,
            }
        } else {
            request
        };
        if SIGN_IN.contains(&path.as_str()) {
            let body: Option<Login> = serde_json::from_slice(request.body()).ok();
            let name = body.as_ref().map(|body| body.username.as_str());
            self.encryption.sign_in(&server, name)?;
        }
        let token = request.headers().get(AUTHORIZATION).cloned();
        let response = self.remote.send(&server, request).await;
        match (path.as_str(), response, token) {
            (PERSON, Ok(response), _) if response.status().is_success() => {
                let (parts, body) = response.into_parts();
                let body = body.collect().await;
                let body = body.map_err(|error| DeviceError::Unreachable(error.to_string()))?;
                let body = body.to_bytes();
                self.encryption.keep_person(body.to_vec()).await;
                Ok(Response::from_parts(parts, body.into()))
            }
            (PERSON, Err(error @ DeviceError::Unreachable(_)), Some(token)) => {
                let person = self.encryption.person(&server, &token).await.ok_or(error)?;
                Ok(([(CONTENT_TYPE, "application/json")], person).into_response())
            }
            (_, response, _) => response,
        }
    }

    async fn remember(&self, profile: Profile) -> Result<(), DeviceError> {
        let mut current = self.profile.write().await;
        self.file
            .write(&profile)
            .map_err(|error| DomainError::internal("device.profile.write.failed", error))?;
        *current = profile;
        Ok(())
    }
}

fn address(server: &Url) -> String {
    server.as_str().trim_end_matches('/').to_owned()
}

fn parse_address(text: &str) -> Result<Url, DomainError> {
    let refused = || {
        DomainError::validation(
            "Enter the full address of your server, such as https://example.com.",
        )
        .with_field("server")
    };
    let url = Url::parse(text.trim()).map_err(|_| refused())?;
    let is_plain = url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    if !matches!(url.scheme(), "http" | "https") || !is_plain {
        return Err(refused());
    }
    Ok(url)
}
