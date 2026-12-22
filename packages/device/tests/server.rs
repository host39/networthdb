//! What the app does with the requests of its window, against a small server.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::Request as Received;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use axum::routing::get;
use http_body_util::BodyExt;
use networthdb_device::{Device, MemoryStore, Options};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::net::TcpListener;

async fn serve(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let address = listener.local_addr().expect("the address");
    tokio::spawn(async move { axum::serve(listener, router).await });
    address
}

/// Answers every request with what it received.
async fn echo(request: Received) -> String {
    let (parts, body) = request.into_parts();
    let body = body.collect().await.expect("the body").to_bytes();
    let header = |name| {
        let value = parts.headers.get(name);
        value
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    json!({
        "method": parts.method.as_str(),
        "path": parts.uri.to_string(),
        "token": header("authorization"),
        "type": header("content-type"),
        "agent": header("user-agent"),
        "origin": header("origin"),
        "body": String::from_utf8_lossy(&body),
    })
    .to_string()
}

fn open(folder: &TempDir) -> Device {
    Device::open(Options {
        folder: folder.path().join("app"),
        name: "NetworthDB for Tests",
        secrets: Arc::new(MemoryStore::default()),
        mail_folder: None,
    })
    .expect("the app opens")
}

async fn ask(device: &Device, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, "Bearer token")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, "tauri://localhost")
        .body(Bytes::from(body.to_string()))
        .expect("a request");
    read(device.handle(request).await).await
}

async fn read(response: Response<Body>) -> (StatusCode, Value) {
    let status = response.status();
    let body = response.into_body().collect().await.expect("the body");
    let body = serde_json::from_slice(&body.to_bytes()).unwrap_or(Value::Null);
    (status, body)
}

#[tokio::test]
async fn sends_requests_to_the_connected_server() {
    let router = Router::new()
        .route("/health", get(|| async {}))
        .fallback(echo);
    // Under a path, as behind a proxy.
    let address = serve(Router::new().nest("/money", router)).await;
    let folder = TempDir::new().expect("a folder");
    let device = open(&folder);

    let (status, body) = ask(&device, Method::GET, "/api/v1/accounts", Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "NO_SERVER");

    let server = format!("http://{address}/money");
    let connect = json!({ "server": format!(" {server}/ ") });
    let (status, body) = ask(&device, Method::PUT, "/device", connect).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    // The next start knows the server.
    let device = open(&folder);
    let (_, body) = ask(&device, Method::GET, "/device", Value::Null).await;
    assert_eq!(body["data"]["server"], server);

    let path = "/api/auth/sessions?search=a%20b";
    let (status, body) = ask(&device, Method::POST, path, json!({ "name": "Savings" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "method": "POST",
            "path": path,
            "token": "Bearer token",
            "type": "application/json",
            "agent": "NetworthDB for Tests",
            "origin": null,
            "body": r#"{"name":"Savings"}"#,
        })
    );

    let (status, _) = ask(&device, Method::DELETE, "/device", Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = ask(&device, Method::GET, "/device", Value::Null).await;
    assert_eq!(body["data"]["server"], Value::Null);
}

#[tokio::test]
async fn refuses_what_is_not_a_server() {
    let folder = TempDir::new().expect("a folder");
    let device = open(&folder);
    let other = serve(Router::new()).await;
    for (server, expected) in [
        ("networthdb.example.com".to_owned(), StatusCode::BAD_REQUEST),
        ("ftp://example.com".to_owned(), StatusCode::BAD_REQUEST),
        (
            "https://a:b@example.com".to_owned(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "https://example.com/?a=1".to_owned(),
            StatusCode::BAD_REQUEST,
        ),
        (format!("http://{other}"), StatusCode::BAD_REQUEST),
        // Nobody listens on port 1.
        ("http://127.0.0.1:1".to_owned(), StatusCode::BAD_GATEWAY),
    ] {
        let body = json!({ "server": server });
        let (status, body) = ask(&device, Method::PUT, "/device", body).await;
        assert_eq!(status, expected, "{server}: {body}");
    }
    let (_, body) = ask(&device, Method::GET, "/device", Value::Null).await;
    assert_eq!(body["data"]["server"], Value::Null);
}
