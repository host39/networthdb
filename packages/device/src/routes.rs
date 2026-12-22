//! `/device`: what the window asks the app itself.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::State as Shared;
use axum::http::{Request, Response, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use networthdb_contracts::{ConnectRequest, DetailsResponse, DeviceStatus};
use networthdb_core::DomainError;
use networthdb_middleware::JsonBody;
use url::Url;

use crate::State;
use crate::error::DeviceError;
use crate::profile::Profile;

pub fn router() -> Router<Arc<State>> {
    Router::new().route("/", get(status).put(connect).delete(disconnect))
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
    state
        .remember(Profile {
            server: Some(server),
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn disconnect(Shared(state): Shared<Arc<State>>) -> Result<StatusCode, DeviceError> {
    state.remember(Profile::default()).await?;
    Ok(StatusCode::NO_CONTENT)
}

impl State {
    pub async fn forward(&self, request: Request<Bytes>) -> Response<Body> {
        let server = self.profile.read().await.server.clone();
        let answer = match server {
            Some(server) => self.remote.send(&server, request).await,
            None => Err(DeviceError::NoServer),
        };
        answer.unwrap_or_else(IntoResponse::into_response)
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
