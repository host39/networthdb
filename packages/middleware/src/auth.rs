//! The rsauth adapter: the signed-in caller for handlers, and rsauth's errors as this API's.
//!
//! The API mounts rsauth's router under `/api` and its guard in front of `/api/v1`. Handlers
//! behind the guard take a [`Caller`], so they never name rsauth types.

use std::sync::Arc;

use axum::extract::{FromRequestParts, Request, State};
use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use networthdb_core::{DomainError, UserId};
use rsauth::{ACCESS_TOKEN_PREFIX, AuthError, AuthService, AuthUser, Guard, Scope, bearer};
use tower::{Layer, ServiceExt};

use crate::error_handler::HttpError;

/// Stands in front of routes that serve people and programs alike. A session passes `guard`. An
/// access token (`docs/mcp.md`) needs the scope `read` for a `GET` and `write` for all else.
pub async fn session_or_token(
    State(guard): State<Guard>,
    mut request: Request,
    next: Next,
) -> Response {
    let guard = match token(request.headers()) {
        Some(token) if token.starts_with(ACCESS_TOKEN_PREFIX) => {
            request.extensions_mut().insert(ProgramCaller);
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

fn token(headers: &HeaderMap) -> Option<&str> {
    let header = headers.get(AUTHORIZATION)?;
    header.to_str().ok().and_then(bearer)
}

/// The caller of a guarded route. On the server that is who signed in: the guard reads the account and the session on every
/// request, so a disabled account or a revoked session loses access at once. An app that mounts the
/// routes on the device puts the owner of its database into the extensions of the request instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Caller(pub UserId);

/// Marks requests made through an access token or the native program listener.
#[derive(Clone, Copy)]
pub struct ProgramCaller;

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

/// The session of a request, for a route that reads a long body as it arrives. Its guard streams
/// and checks the session only before the body. An `Extension` with the [`AuthService`] stands
/// around the route.
pub struct Session(Option<(Arc<AuthService>, String)>);

impl Session {
    /// Fails once the session has ended. Call it when the body is here, before a change.
    pub async fn check(&self) -> Result<(), HttpError> {
        let Some((auth, token)) = &self.0 else {
            return Ok(());
        };
        auth.verify(token).await?;
        Ok(())
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Session {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        if parts.extensions.get::<Caller>().is_some() {
            // On the device, where nobody can end it.
            return Ok(Self(None));
        }
        let auth = parts.extensions.get::<Arc<AuthService>>().cloned();
        let auth = auth.ok_or_else(|| {
            DomainError::internal("middleware.session.missing", "no `AuthService` extension")
        })?;
        let token = token(&parts.headers).ok_or(AuthError::Unauthorized)?;
        Ok(Self(Some((auth, token.to_owned()))))
    }
}

impl From<AuthError> for HttpError {
    fn from(error: AuthError) -> Self {
        Self::Auth(Box::new(error.into()))
    }
}
