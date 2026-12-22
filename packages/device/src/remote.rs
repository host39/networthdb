//! The server, over HTTPS.

use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderName, USER_AGENT};
use axum::http::{HeaderValue, Request, Response};
use http_body_util::{BodyExt, Full};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use rustls::crypto::aws_lc_rs::default_provider;
use url::Url;

use crate::error::{DeviceError, StartError};

/// Longer than the server gives itself for an answer.
const TIMEOUT: Duration = Duration::from_secs(70);
/// A backup, a restore, or encryption on or off.
const LONG_TIMEOUT: Duration = Duration::from_secs(16 * 60);
/// What the window may tell the server.
const HEADERS: [HeaderName; 4] = [
    ACCEPT,
    AUTHORIZATION,
    CONTENT_TYPE,
    HeaderName::from_static("x-key-id"),
];

pub struct Remote {
    http: Client<HttpsConnector<HttpConnector>, Full<Bytes>>,
    name: HeaderValue,
}

impl Remote {
    pub fn new(name: &'static str) -> Result<Self, StartError> {
        let builder = HttpsConnectorBuilder::new();
        // Android has no folder with certificates that every version shares.
        #[cfg(target_os = "android")]
        let builder = builder
            .with_provider_and_webpki_roots(default_provider())
            .map_err(|error| StartError::Certificates(std::io::Error::other(error)))?;
        #[cfg(not(target_os = "android"))]
        let builder = builder
            .with_provider_and_native_roots(default_provider())
            .map_err(StartError::Certificates)?;
        Ok(Self {
            http: Client::builder(TokioExecutor::new())
                .build(builder.https_or_http().enable_http1().build()),
            name: HeaderValue::from_static(name),
        })
    }

    /// Sends the request to the same path under `server`.
    pub async fn send(
        &self,
        server: &Url,
        request: Request<Bytes>,
    ) -> Result<Response<Body>, DeviceError> {
        let unreachable = |error: &dyn std::error::Error| {
            let cause = error.source().map(ToString::to_string);
            DeviceError::Unreachable(cause.unwrap_or_else(|| error.to_string()))
        };
        let (parts, body) = request.into_parts();
        let path = parts.uri.path_and_query().map_or("/", |path| path.as_str());
        let is_long = [
            "/api/v1/backup/",
            "/api/v1/encryption/seal",
            "/api/v1/encryption/open",
        ]
        .iter()
        .any(|start| path.starts_with(start));
        let limit = if is_long { LONG_TIMEOUT } else { TIMEOUT };
        let mut remote = Request::builder()
            .method(parts.method)
            .uri(format!("{}{path}", server.as_str().trim_end_matches('/')))
            .header(USER_AGENT, &self.name);
        for name in HEADERS {
            if let Some(value) = parts.headers.get(&name) {
                remote = remote.header(name, value);
            }
        }
        let remote = remote
            .body(Full::new(body))
            .map_err(|error| unreachable(&error))?;
        // The body too, so that nothing waits for ever on a server that stops in the middle.
        let answer = async {
            let response = self.http.request(remote).await;
            let (parts, body) = response.map_err(|error| unreachable(&error))?.into_parts();
            let body = body.collect().await.map_err(|error| unreachable(&error))?;
            Ok::<_, DeviceError>(Response::from_parts(parts, Body::from(body.to_bytes())))
        };
        let answer = tokio::time::timeout(limit, answer).await;
        let answer = answer.map_err(|error| unreachable(&error))??;
        if matches!(answer.status().as_u16(), 502..=504) {
            // The proxy in front of the server.
            return Err(DeviceError::Unreachable(answer.status().to_string()));
        }
        Ok(answer)
    }
}
