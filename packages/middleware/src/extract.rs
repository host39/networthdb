//! Request extractors that fail with the shared error body instead of axum's plain text.

use axum::extract::multipart::{Multipart, MultipartError};
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::StatusCode;
use axum::http::request::Parts;
use networthdb_contracts::ErrorResponse;
use networthdb_core::DomainError;
use serde::de::DeserializeOwned;

use crate::error_handler::HttpError;

/// JSON request body. Use instead of `axum::Json` in handlers so malformed bodies get a `400`
/// with `code: VALIDATION_ERROR`, oversized bodies a `413`, and a missing content type a `415`.
#[derive(Clone, Copy, Debug, Default)]
pub struct JsonBody<T>(pub T);

impl<S, T> FromRequest<S> for JsonBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = HttpError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(request, state).await {
            Ok(axum::Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(reject(&rejection)),
        }
    }
}

/// Query string. Malformed values get a `400` with `code: VALIDATION_ERROR`.
#[derive(Clone, Copy, Debug, Default)]
pub struct QueryParams<T>(pub T);

impl<S, T> FromRequestParts<S> for QueryParams<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(Self(value)),
            Err(_) => Err(invalid_request(
                "query",
                "Request query parameters are invalid.",
            )),
        }
    }
}

/// Path parameters. Malformed ones get a `400` with `code: VALIDATION_ERROR`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PathParams<T>(pub T);

impl<S, T> FromRequestParts<S> for PathParams<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(Self(value)),
            Err(_) => Err(invalid_request(
                "path",
                "Request path parameters are invalid.",
            )),
        }
    }
}

/// `multipart/form-data` body.
#[derive(Debug)]
pub struct FormBody(pub Multipart);

impl<S: Send + Sync> FromRequest<S> for FormBody {
    type Rejection = HttpError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Multipart::from_request(request, state).await {
            Ok(form) => Ok(Self(form)),
            Err(_) => Err(HttpError::Status {
                status: StatusCode::UNSUPPORTED_MEDIA_TYPE,
                body: Box::new(ErrorResponse::new(
                    "Request body must be a form (Content-Type: multipart/form-data).",
                    "UNSUPPORTED_MEDIA_TYPE",
                )),
            }),
        }
    }
}

impl From<MultipartError> for HttpError {
    fn from(error: MultipartError) -> Self {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            too_large()
        } else {
            invalid_request("body", "Request form data is invalid.")
        }
    }
}

fn too_large() -> HttpError {
    HttpError::Status {
        status: StatusCode::PAYLOAD_TOO_LARGE,
        body: Box::new(ErrorResponse::new(
            "Request body is too large.",
            "PAYLOAD_TOO_LARGE",
        )),
    }
}

fn reject(rejection: &JsonRejection) -> HttpError {
    match rejection.status() {
        StatusCode::PAYLOAD_TOO_LARGE => too_large(),
        StatusCode::UNSUPPORTED_MEDIA_TYPE => HttpError::Status {
            status: StatusCode::UNSUPPORTED_MEDIA_TYPE,
            body: Box::new(ErrorResponse::new(
                "Request body must be JSON (Content-Type: application/json).",
                "UNSUPPORTED_MEDIA_TYPE",
            )),
        },
        _ => invalid_request(
            "body",
            match rejection {
                JsonRejection::JsonDataError(_) => {
                    "Request JSON does not match the expected fields and types."
                }
                JsonRejection::JsonSyntaxError(_) => "Request body contains malformed JSON.",
                _ => "Request JSON could not be read.",
            },
        ),
    }
}

// Parser errors can contain submitted values and keys. Use only a fixed request component and reason.
fn invalid_request(field: &'static str, message: &'static str) -> HttpError {
    DomainError::validation(message).with_field(field).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{self, Write};
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Body;
    use axum::routing::post;
    use http_body_util::BodyExt;
    use serde::Deserialize;
    use tower::ServiceExt;

    #[derive(Deserialize)]
    struct Input {
        title: String,
        count: u32,
    }

    async fn send(content_type: &str, body: &'static str) -> (StatusCode, serde_json::Value) {
        let app = Router::new().route(
            "/",
            post(|JsonBody(input): JsonBody<Input>| async move {
                format!("{}: {}", input.title, input.count)
            }),
        );
        let request = Request::builder()
            .method("POST")
            .uri("/")
            .header("content-type", content_type)
            .body(Body::from(body))
            .expect("request");
        let response = app.oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    #[tokio::test]
    async fn accepts_valid_json() {
        let (status, _) = send("application/json", r#"{"title":"Hello","count":1}"#).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn rejects_missing_fields_as_validation_errors() {
        let (status, body) = send("application/json", "{}").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_ERROR");
    }

    #[tokio::test]
    async fn rejects_other_content_types() {
        let (status, body) = send("text/plain", "{}").await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(body["code"], "UNSUPPORTED_MEDIA_TYPE");
    }

    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<u8>>>);

    impl Write for Logs {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("logs").write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn keeps_rejected_values_out_of_responses_and_logs() {
        let logs = Logs::default();
        let output = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || output.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);

        let (status, body) = send(
            "application/json",
            r#"{"title":"Hello","count":"private-value"}"#,
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_ERROR");
        assert_eq!(body["field"], "body");
        assert!(!body.to_string().contains("private-value"));
        let logs = logs.0.lock().expect("logs");
        let logs = str::from_utf8(&logs).expect("UTF-8 logs");
        assert!(logs.contains("field=\"body\""));
        assert!(logs.contains("expected fields and types"));
        assert!(!logs.contains("private-value"));
    }
}
