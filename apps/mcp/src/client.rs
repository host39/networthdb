//! The API over HTTPS.

use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Bytes;
use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use hyper::{Method, Request, StatusCode};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use rustls::crypto::aws_lc_rs::default_provider;
use serde_json::Value;
use thiserror::Error;
use url::{Host, Url};

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ANSWER_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("{0} is not set.")]
    Missing(&'static str),
    #[error(
        "NETWORTHDB_URL must be the https:// address of the server (http:// only for localhost)."
    )]
    Address,
    #[error("NETWORTHDB_TOKEN is not an access token.")]
    Token,
    #[error("The certificates of this system cannot be read: {0}")]
    Certificates(#[source] std::io::Error),
    #[error("The server cannot be reached: {0}")]
    Unreachable(String),
    #[error("The server did not accept the access token. It may be expired or revoked.")]
    Unauthorized,
    #[error("The server refused ({status}): {body}")]
    Refused { status: StatusCode, body: Value },
}

pub struct Client {
    /// With a path that ends in `/api/v1`.
    base: Url,
    authorization: HeaderValue,
    http: hyper_util::client::legacy::Client<HttpsConnector<HttpConnector>, Full<Bytes>>,
}

impl Client {
    pub fn new(address: &str, token: &str) -> Result<Self, ClientError> {
        let mut authorization = HeaderValue::from_str(&format!("Bearer {}", token.trim()))
            .map_err(|_| ClientError::Token)?;
        authorization.set_sensitive(true);
        let https = HttpsConnectorBuilder::new()
            .with_provider_and_native_roots(default_provider())
            .map_err(ClientError::Certificates)?
            .https_or_http()
            .enable_http1()
            .build();
        Ok(Self {
            base: base(address)?,
            authorization,
            http: hyper_util::client::legacy::Client::builder(TokioExecutor::new()).build(https),
        })
    }

    /// `path` holds the segments after `/api/v1`. The answer is `null` when it has no body.
    pub async fn send<'a>(
        &self,
        method: Method,
        path: impl Iterator<Item = &'a str>,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Value, ClientError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| ClientError::Address)?
            .extend(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let unreachable = |error: &dyn std::error::Error| {
            let cause = error.source().map(|cause| format!(": {cause}"));
            ClientError::Unreachable(format!("{error}{}", cause.unwrap_or_default()))
        };
        let body = body.map(Value::to_string).unwrap_or_default();
        let request = Request::builder()
            .method(method)
            .uri(url.as_str())
            .header(AUTHORIZATION, &self.authorization)
            .header(CONTENT_TYPE, "application/json")
            .body(Full::from(body))
            .map_err(|error| unreachable(&error))?;
        let exchange = async {
            let response = self
                .http
                .request(request)
                .await
                .map_err(|error| unreachable(&error))?;
            let status = response.status();
            let bytes = Limited::new(response.into_body(), MAX_ANSWER_BYTES)
                .collect()
                .await
                .map_err(|error| ClientError::Unreachable(error.to_string()))?
                .to_bytes();
            Ok((status, bytes))
        };
        let (status, bytes) = tokio::time::timeout(TIMEOUT, exchange)
            .await
            .map_err(|_| ClientError::Unreachable("no answer in time".to_owned()))??;
        let body = serde_json::from_slice(&bytes);
        match status {
            StatusCode::UNAUTHORIZED => Err(ClientError::Unauthorized),
            StatusCode::NO_CONTENT => Ok(Value::Null),
            _ if status.is_success() => body.map_err(|_| {
                ClientError::Unreachable("the answer is not from NetworthDB".to_owned())
            }),
            _ => Err(ClientError::Refused {
                status,
                body: body.unwrap_or_default(),
            }),
        }
    }
}

/// The token never crosses a network in the clear, so `http` is for this device only.
fn base(address: &str) -> Result<Url, ClientError> {
    let mut url = Url::parse(address.trim()).map_err(|_| ClientError::Address)?;
    let local = match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    };
    let safe = url.scheme() == "https" || (url.scheme() == "http" && local);
    if !safe || !url.username().is_empty() || url.password().is_some() {
        return Err(ClientError::Address);
    }
    url.set_query(None);
    url.set_fragment(None);
    url.path_segments_mut()
        .map_err(|()| ClientError::Address)?
        .pop_if_empty()
        .extend(["api", "v1"]);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_https_except_on_this_device() {
        for (address, expected) in [
            (
                "https://money.example.com",
                "https://money.example.com/api/v1",
            ),
            (
                "https://example.com/money/?a=1",
                "https://example.com/money/api/v1",
            ),
            ("http://localhost:3000", "http://localhost:3000/api/v1"),
            ("http://[::1]:3000", "http://[::1]:3000/api/v1"),
        ] {
            assert_eq!(base(address).expect(address).as_str(), expected);
        }
        for address in [
            "http://money.example.com",
            "http://localhost.example.com",
            "https://name@example.com",
            "ftp://localhost",
            "money.example.com",
        ] {
            assert!(base(address).is_err(), "{address}");
        }
    }
}
