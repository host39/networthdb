//! The API over HTTPS or the native app's Unix socket.

#[cfg(target_os = "linux")]
use std::fs::File;
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
#[cfg(target_os = "linux")]
use std::os::unix::fs::MetadataExt;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
#[cfg(target_os = "linux")]
use hyper::client::conn::http1;
use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
#[cfg(target_os = "linux")]
use hyper_util::rt::TokioIo;
use rustls::crypto::aws_lc_rs::default_provider;
use serde_json::Value;
use thiserror::Error;
#[cfg(target_os = "linux")]
use tokio::net::UnixStream;
use url::{Host, Url};

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ANSWER_BYTES: usize = 32 * 1024 * 1024;
const LOCAL_TOKEN_PREFIXES: [&str; 2] = ["networthdb_app_", "networthdb_socket_"];

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("{0} is not set.")]
    Missing(&'static str),
    #[error(
        "NETWORTHDB_URL must be the https:// address of the server (http:// only for localhost), or the unix:// address shown in the Linux app."
    )]
    Address,
    #[error("NETWORTHDB_TOKEN is not an access token.")]
    Token,
    #[error("A Linux app token requires the unix:// address shown in the app.")]
    LocalTokenAddress,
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
    transport: Transport,
}

enum Transport {
    Http(hyper_util::client::legacy::Client<HttpsConnector<HttpConnector>, Full<Bytes>>),
    #[cfg(target_os = "linux")]
    Socket(PathBuf),
}

impl Client {
    pub fn new(address: &str, token: &str) -> Result<Self, ClientError> {
        let address = address.trim();
        let token = token.trim();
        let mut authorization =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| ClientError::Token)?;
        authorization.set_sensitive(true);
        #[cfg(target_os = "linux")]
        if let Some(path) = address.strip_prefix("unix://") {
            return Ok(Self {
                base: base("http://localhost")?,
                authorization,
                transport: Transport::Socket(socket_path(path)?),
            });
        }
        if LOCAL_TOKEN_PREFIXES
            .iter()
            .any(|prefix| token.starts_with(prefix))
        {
            return Err(ClientError::LocalTokenAddress);
        }
        let https = HttpsConnectorBuilder::new()
            .with_provider_and_native_roots(default_provider())
            .map_err(ClientError::Certificates)?
            .https_or_http()
            .enable_http1()
            .build();
        Ok(Self {
            base: base(address)?,
            authorization,
            transport: Transport::Http(
                hyper_util::client::legacy::Client::builder(TokioExecutor::new()).build(https),
            ),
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
        let body = body.map(Value::to_string).unwrap_or_default();
        let request = Request::builder()
            .method(method)
            .uri(url.as_str())
            .header(AUTHORIZATION, &self.authorization)
            .header(CONTENT_TYPE, "application/json")
            .body(Full::from(body))
            .map_err(unreachable)?;
        let exchange = self.transport.exchange(request);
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

impl Transport {
    async fn exchange(
        &self,
        request: Request<Full<Bytes>>,
    ) -> Result<(StatusCode, Bytes), ClientError> {
        match self {
            Self::Http(client) => {
                read_response(client.request(request).await.map_err(unreachable)?).await
            }
            #[cfg(target_os = "linux")]
            Self::Socket(path) => send_to_socket(path, request).await,
        }
    }
}

fn unreachable(error: impl std::error::Error) -> ClientError {
    let cause = error.source().map(|cause| format!(": {cause}"));
    ClientError::Unreachable(format!("{error}{}", cause.unwrap_or_default()))
}

async fn read_response(response: Response<Incoming>) -> Result<(StatusCode, Bytes), ClientError> {
    let status = response.status();
    let bytes = Limited::new(response.into_body(), MAX_ANSWER_BYTES)
        .collect()
        .await
        .map_err(|error| ClientError::Unreachable(error.to_string()))?
        .to_bytes();
    Ok((status, bytes))
}

#[cfg(target_os = "linux")]
fn socket_path(path: &str) -> Result<PathBuf, ClientError> {
    let url = Url::parse(&format!("file://{path}")).map_err(|_| ClientError::Address)?;
    if !path.starts_with('/')
        || url.host().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ClientError::Address);
    }
    url.to_file_path().map_err(|()| ClientError::Address)
}

#[cfg(target_os = "linux")]
async fn send_to_socket(
    path: &Path,
    mut request: Request<Full<Bytes>>,
) -> Result<(StatusCode, Bytes), ClientError> {
    use hyper::header::{CONNECTION, HOST};

    let target = request
        .uri()
        .path_and_query()
        .cloned()
        .ok_or(ClientError::Address)?;
    *request.uri_mut() = hyper::Uri::from(target);
    request
        .headers_mut()
        .insert(HOST, HeaderValue::from_static("localhost"));
    request
        .headers_mut()
        .insert(CONNECTION, HeaderValue::from_static("close"));

    let parent = path.parent().ok_or(ClientError::Address)?;
    let socket = path.file_name().ok_or(ClientError::Address)?;
    let directory = File::open(parent).map_err(unreachable)?;
    let metadata = directory.metadata().map_err(unreachable)?;
    let uid = std::fs::metadata("/proc/self").map_err(unreachable)?.uid();
    if !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err(ClientError::Unreachable(
            "the app socket directory must be private".to_owned(),
        ));
    }
    let short = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(socket);
    let stream = UnixStream::connect(short).await.map_err(unreachable)?;
    if stream.peer_cred().map_err(unreachable)?.uid() != uid {
        return Err(ClientError::Unreachable(
            "the app socket belongs to another user".to_owned(),
        ));
    }

    let (mut client, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(unreachable)?;
    let exchange = async {
        let response = client.send_request(request).await.map_err(unreachable)?;
        read_response(response).await
    };
    tokio::pin!(exchange);
    let closed = tokio::select! {
        biased;
        result = &mut exchange => return result,
        closed = connection => closed,
    };
    closed.map_err(unreachable)?;
    exchange.await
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

    #[test]
    fn app_tokens_are_only_for_a_socket() {
        for token in ["networthdb_app_test", "networthdb_socket_test"] {
            assert!(matches!(
                Client::new("http://127.0.0.1:47821", token),
                Err(ClientError::LocalTokenAddress)
            ));
        }
    }
}
