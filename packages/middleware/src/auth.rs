//! The rsauth adapter: the signed-in caller for handlers, and rsauth's errors as this API's.
//!
//! The API mounts rsauth's router under `/api` and its guard in front of `/api/v1`. Handlers
//! behind the guard take a [`Caller`], so they never name rsauth types.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use networthdb_core::UserId;
use rsauth::AuthUser;

use crate::error_handler::HttpError;

/// The signed-in caller of a guarded route. The guard reads the account and the session on every
/// request, so a disabled account or a revoked session loses access at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Caller(pub UserId);

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // On a route without the guard this answers `500` and logs `rsauth.guard.missing`.
        AuthUser::from_request_parts(parts, state)
            .await
            .map(|user| Self(UserId::new(user.user_id.as_uuid())))
            .map_err(|error| HttpError::Auth(Box::new(error)))
    }
}
