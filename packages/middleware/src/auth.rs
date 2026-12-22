//! The rsauth adapter: the signed-in caller for handlers, and rsauth's errors as this API's.
//!
//! The API mounts rsauth's router under `/api` and its guard in front of `/api/v1`. Handlers
//! behind the guard take a [`Caller`], so they never name rsauth types.

use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use networthdb_core::UserId;
use rsauth::{ACCESS_TOKEN_PREFIX, AuthUser, Guard, Scope, bearer};
use tower::{Layer, ServiceExt};

use crate::error_handler::HttpError;

/// Stands in front of routes that serve people and programs alike. A session passes `guard`. An
/// access token (`docs/mcp.md`) needs the scope `read` for a `GET` and `write` for all else.
pub async fn session_or_token(
    State(guard): State<Guard>,
    request: Request,
    next: Next,
) -> Response {
    let header = request.headers().get(AUTHORIZATION);
    let credential = header
        .and_then(|value| value.to_str().ok())
        .and_then(bearer);
    let guard = match credential {
        Some(token) if token.starts_with(ACCESS_TOKEN_PREFIX) => {
            guard.scope(if request.method().is_safe() {
                Scope::Read
            } else {
                Scope::Write
            })
        }
        _ => guard,
    };
    guard.layer(next).oneshot(request).await.into_response()
}

/// The caller of a guarded route. On the server that is who signed in: the guard reads the account and the session on every
/// request, so a disabled account or a revoked session loses access at once. An app that mounts the
/// routes on the device puts the owner of its database into the extensions of the request instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Caller(pub UserId);

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if let Some(owner) = parts.extensions.get::<Self>() {
            return Ok(*owner);
        }
        // On a route without the guard this answers `500` and logs `rsauth.guard.missing`.
        AuthUser::from_request_parts(parts, state)
            .await
            .map(|user| Self(UserId::new(user.user_id.as_uuid())))
            .map_err(|error| HttpError::Auth(Box::new(error)))
    }
}
