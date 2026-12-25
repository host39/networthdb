//! Lets a program on this computer, such as the MCP server (`docs/mcp.md`), use the books of an
//! encrypted account. It speaks the server's API on a socket in the user's private app folder.

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, HOST, ORIGIN};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use networthdb_contracts::{ErrorResponse, ProgramAccess};
use networthdb_middleware::{Caller, ProgramCaller};
use networthdb_routes::Books;
use rsauth::base64url;
use rsauth::vault::{OsRandom, Random};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::net::UnixListener;
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, JoinSet};
use url::Url;

use crate::encryption::sync::Sync;
use crate::error::DeviceError;

const SOCKET: &str = "program.sock";
const PREFIX: &str = "networthdb_socket_";

/// What a program needs to get in. The device keeps it sealed with the key of the account.
#[derive(Clone, Deserialize, Serialize)]
pub struct Pass {
    pub access: ProgramAccess,
    pub token: String,
}

impl Pass {
    pub fn new(access: ProgramAccess) -> Self {
        let mut secret = [0; 32];
        OsRandom.fill(&mut secret);
        Self {
            access,
            token: format!("{PREFIX}{}", base64url::encode(&secret)),
        }
    }

    /// Tokens copied for a loopback listener may have been disclosed before updating the app.
    pub fn use_socket(self) -> Self {
        if self.token.starts_with(PREFIX) {
            self
        } else {
            Self::new(self.access)
        }
    }
}

/// Answers programs until it is dropped. Open connections end with it, so that a token that was
/// taken back is of no more use.
pub struct Listener {
    path: PathBuf,
    close: Option<oneshot::Sender<()>>,
    server: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn start(folder: &Path, pass: Pass, sync: Sync, books: Books) -> io::Result<Self> {
        let listener = bind(folder)?;
        let (close, dropped) = oneshot::channel();
        let server = tokio::spawn(serve(listener, router(pass, sync, books), dropped));
        Ok(Self {
            path: folder.join(SOCKET),
            close: Some(close),
            server: Some(server),
        })
    }

    pub fn url(&self) -> Result<String, DeviceError> {
        if self.server.as_ref().is_some_and(JoinHandle::is_finished) {
            return Err(DeviceError::ProgramsUnavailable(
                "the socket has stopped listening".to_owned(),
            ));
        }
        let file = Url::from_file_path(&self.path).map_err(|()| {
            DeviceError::ProgramsUnavailable("the socket needs an absolute path".to_owned())
        })?;
        Ok(format!("unix{}", &file.as_str()["file".len()..]))
    }

    pub async fn stop(mut self) {
        self.close.take();
        if let Some(server) = self.server.take() {
            let _ = server.await;
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.close.take();
        if let Some(server) = &self.server {
            server.abort();
        }
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, "device.programs.socket-remove.failed");
        }
    }
}

fn bind(folder: &Path) -> io::Result<UnixListener> {
    // The address passed to the kernel has at most 107 bytes, even if the data directory is long.
    let directory = File::open(folder)?;
    let short = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(SOCKET);
    match UnixListener::bind(&short) {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            let path = folder.join(SOCKET);
            if !std::fs::symlink_metadata(&path)?.file_type().is_socket() {
                return Err(error);
            }
            match std::os::unix::net::UnixStream::connect(&short) {
                Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                    std::fs::remove_file(path)?;
                    UnixListener::bind(short)
                }
                _ => Err(error),
            }
        }
        result => result,
    }
}

async fn serve(listener: UnixListener, app: Router, mut dropped: oneshot::Receiver<()>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = &mut dropped => break,
            _ = connections.join_next(), if !connections.is_empty() => {},
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    let service = TowerToHyperService::new(app.clone());
                    connections.spawn(async move {
                        let _ = http1::Builder::new().serve_connection(TokioIo::new(stream), service).await;
                    });
                }
                Err(error) => {
                    tracing::warn!(error = %error, "device.programs.stopped");
                    break;
                }
            },
        }
    }
    connections.shutdown().await;
}

fn router(pass: Pass, sync: Sync, books: Books) -> Router {
    let (shared, _) = networthdb_routes::shared().split_for_parts();
    Router::new()
        .nest("/api/v1", shared)
        .layer(from_fn_with_state((pass, sync), check))
        .with_state(books)
}

async fn check(
    State((pass, sync)): State<(Pass, Sync)>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Err(refusal) = admit(&pass, &request) {
        return *refusal;
    }
    match sync.is_ready().await {
        Ok(true) => {}
        Ok(false) => {
            let status = StatusCode::SERVICE_UNAVAILABLE;
            let text = "The app is still loading the account.";
            return *refuse(status, text, "ENCRYPTION_REQUIRED");
        }
        Err(error) => return DeviceError::from(error).into_response(),
    }
    request.extensions_mut().insert(Caller(sync.user));
    request.extensions_mut().insert(ProgramCaller);
    next.run(request).await
}

fn refuse(status: StatusCode, text: &str, code: &str) -> Box<Response> {
    Box::new((status, Json(ErrorResponse::new(text, code))).into_response())
}

fn admit(pass: &Pass, request: &Request) -> Result<(), Box<Response>> {
    let header = |name| {
        let value = request.headers().get(name);
        value.and_then(|value| value.to_str().ok()).unwrap_or("")
    };
    // A page in a browser never gets in, not even one whose name points to this address.
    let is_here = header(HOST) == "localhost";
    if !is_here || request.headers().contains_key(ORIGIN) {
        return Err(refuse(StatusCode::FORBIDDEN, "Not allowed.", "FORBIDDEN"));
    }
    let token = header(AUTHORIZATION).strip_prefix("Bearer ").unwrap_or("");
    if !bool::from(token.as_bytes().ct_eq(pass.token.as_bytes())) {
        let status = StatusCode::UNAUTHORIZED;
        return Err(refuse(status, "Unknown token.", "UNAUTHORIZED"));
    }
    if pass.access == ProgramAccess::Read && !request.method().is_safe() {
        let text = "This token can only read.";
        return Err(refuse(StatusCode::FORBIDDEN, text, "SCOPE_MISSING"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use axum::routing::get;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixStream;

    #[tokio::test]
    async fn connects_at_long_paths_and_replaces_a_stale_socket() {
        let temp = TempDir::new().expect("a temporary folder");
        let folders = temp.path().join("x".repeat(120));
        std::fs::create_dir(&folders).expect("a long path");
        drop(bind(&folders).expect("the long path binds"));
        let listener = bind(&folders).expect("the stale socket is replaced");
        let folder = File::open(&folders).expect("a directory file descriptor");
        let address = format!("/proc/self/fd/{}/{}", folder.as_raw_fd(), SOCKET);
        let stream = UnixStream::connect(address)
            .await
            .expect("the socket accepts");
        let (_, _) = listener.accept().await.expect("a connection");
        drop(stream);
    }

    #[tokio::test]
    async fn closing_the_listener_cancels_active_requests() {
        let temp = TempDir::new().expect("a temporary folder");
        let listener = bind(temp.path()).expect("a socket");
        let (reported, received) = oneshot::channel();
        let reported = std::sync::Arc::new(tokio::sync::Mutex::new(Some(reported)));
        let app = Router::new().route(
            "/wait",
            get(move || async move {
                if let Some(reported) = reported.lock().await.take() {
                    let _ = reported.send(());
                }
                std::future::pending::<()>().await;
            }),
        );
        let (close, dropped) = oneshot::channel();
        let server = tokio::spawn(serve(listener, app, dropped));
        let mut connection = UnixStream::connect(temp.path().join(SOCKET))
            .await
            .expect("connect");
        connection
            .write_all(b"GET /wait HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .await
            .expect("request");
        received.await.expect("request reached the app");
        drop(close);
        server.await.expect("server stopped");
        assert_eq!(
            connection.read(&mut [0]).await.expect("connection closed"),
            0
        );
    }
}
