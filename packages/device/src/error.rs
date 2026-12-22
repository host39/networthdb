use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use networthdb_contracts::ErrorResponse;
use networthdb_core::DomainError;
use networthdb_middleware::HttpError;
use thiserror::Error;

/// The app cannot start.
#[derive(Debug, Error)]
pub enum StartError {
    #[error("The app's folder cannot be used: {0}")]
    Folder(#[from] std::io::Error),
    #[error("The certificates of this system cannot be read: {0}")]
    Certificates(#[source] std::io::Error),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

/// Why a request of the window has no answer from the server.
#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("Connect to your server first.")]
    NoServer,
    #[error("Programs cannot be let in: {0}")]
    ProgramsUnavailable(String),
    #[error("Sign in first.")]
    SignedOut,
    #[error("The server cannot be reached.")]
    Unreachable(String),
    /// The server's own answer, which the window gets as it is.
    #[error("{}", .1.error)]
    Refused(StatusCode, Box<ErrorResponse>),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

impl IntoResponse for DeviceError {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::Domain(error) => return HttpError::from(error).into_response(),
            Self::Refused(status, body) => {
                return HttpError::Status { status, body }.into_response();
            }
            Self::ProgramsUnavailable(_) => (StatusCode::CONFLICT, "PROGRAMS_UNAVAILABLE"),
            Self::SignedOut => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            Self::NoServer => (StatusCode::CONFLICT, "NO_SERVER"),
            Self::Unreachable(ref reason) => {
                tracing::warn!(reason, "device.server.unreachable");
                (StatusCode::BAD_GATEWAY, "SERVER_UNREACHABLE")
            }
        };
        let body = Box::new(ErrorResponse::new(self.to_string(), code));
        HttpError::Status { status, body }.into_response()
    }
}
