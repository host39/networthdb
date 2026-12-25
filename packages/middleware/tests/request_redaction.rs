//! A dedicated test binary keeps other tests from registering logging callsites before capture.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::routing::post;
use networthdb_middleware::JsonBody;
use serde::Deserialize;
use tower::ServiceExt;

#[derive(Deserialize)]
struct Input {
    count: u32,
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
    tracing::subscriber::set_global_default(subscriber)
        .expect("the test owns the tracing subscriber");

    let app = Router::new().route(
        "/",
        post(|JsonBody(input): JsonBody<Input>| async move { input.count.to_string() }),
    );
    let request = Request::builder()
        .method("POST")
        .uri("/")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"count":"private-value"}"#))
        .expect("request");
    let response = app.oneshot(request).await.expect("response");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
    let body: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON error");
    assert_eq!(body["code"], "VALIDATION_ERROR");
    assert_eq!(body["field"], "body");
    assert!(!body.to_string().contains("private-value"));
    let logs = logs.0.lock().expect("logs");
    let logs = str::from_utf8(&logs).expect("UTF-8 logs");
    assert!(logs.contains("field=\"body\""));
    assert!(logs.contains("expected fields and types"));
    assert!(!logs.contains("private-value"));
}
