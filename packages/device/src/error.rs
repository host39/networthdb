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
}

/// Why a request of the window has no answer from the server.
#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("Connect to your server first.")]
    NoServer,
    #[error("The server cannot be reached.")]
    Unreachable(String),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

impl IntoResponse for DeviceError {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::Domain(error) => return HttpError::from(error).into_response(),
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
