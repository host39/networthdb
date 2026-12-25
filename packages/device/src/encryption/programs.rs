//! Lets a program on this computer, such as the MCP server (`docs/mcp.md`), use the books of an
//! encrypted account. It speaks the API of the server, on the loopback address only.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, HOST, ORIGIN};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use networthdb_contracts::{ErrorResponse, ProgramAccess};
use networthdb_middleware::{Caller, ProgramCaller};
use networthdb_routes::Books;
use rsauth::base64url;
use rsauth::vault::{OsRandom, Random};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::encryption::sync::Sync;
use crate::error::DeviceError;

/// Always the same one, since it is in the settings of the program.
const PORT: u16 = 47_821;
const TRIES: usize = 20;
const PAUSE: Duration = Duration::from_millis(25);
const PREFIX: &str = "networthdb_app_";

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
}

pub fn url() -> String {
    format!("http://127.0.0.1:{PORT}")
}

/// Answers programs until it is dropped. Open connections end with it, so that a token that was
/// taken back is of no more use.
pub struct Listener(#[expect(dead_code, reason = "its end is the signal")] oneshot::Sender<()>);

impl Listener {
    pub async fn start(pass: Pass, sync: Sync, books: Books) -> Result<Self, DeviceError> {
        let listener = bind()
            .await
            .map_err(|error| DeviceError::ProgramsUnavailable(error.to_string()))?;
        let app = router(pass, sync, books);
        let (sender, dropped) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let end = async {
                let _ = dropped.await;
            };
            let server = axum::serve(listener, app).with_graceful_shutdown(end);
            if let Err(error) = server.await {
                tracing::warn!(error = %error, "device.programs.stopped");
            }
        });
        Ok(Self(sender))
    }
}

/// The listener before this one may need a moment to let go of the address.
async fn bind() -> io::Result<TcpListener> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    for _ in 0..TRIES {
        if let Ok(listener) = TcpListener::bind(address).await {
            return Ok(listener);
        }
        tokio::time::sleep(PAUSE).await;
    }
    TcpListener::bind(address).await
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
    let hosts = [format!("127.0.0.1:{PORT}"), format!("localhost:{PORT}")];
    let is_here = hosts.iter().any(|host| host == header(HOST));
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
