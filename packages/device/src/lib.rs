//! What the Linux and Android apps do outside their window.
//!
//! The window shows the web app, and every request of it comes to [`Device::handle`]. Requests
//! under `/device` are answered here, all others go to the server the person connected to.

mod error;
mod profile;
mod remote;
mod routes;

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Request, Response};
use networthdb_middleware::{method_not_allowed, not_found};
use tokio::sync::RwLock;
use tower::ServiceExt;

pub use crate::error::{DeviceError, StartError};
use crate::profile::{Profile, ProfileFile};
use crate::remote::Remote;

/// What the app that runs this is.
#[derive(Clone, Debug)]
pub struct Options {
    /// The app's own folder. Nobody else may read it.
    pub folder: PathBuf,
    /// How the app names itself to the server, for the list of sessions.
    pub name: &'static str,
}

#[derive(Clone)]
pub struct Device {
    state: Arc<State>,
    routes: Router,
}

struct State {
    remote: Remote,
    file: ProfileFile,
    profile: RwLock<Profile>,
}

impl Device {
    pub fn open(options: Options) -> Result<Self, StartError> {
        let file = ProfileFile::new(&options.folder)?;
        let state = Arc::new(State {
            remote: Remote::new(options.name)?,
            profile: RwLock::new(file.read()?),
            file,
        });
        let routes = Router::new()
            .nest("/device", routes::router())
            .method_not_allowed_fallback(method_not_allowed)
            .fallback(not_found)
            .with_state(Arc::clone(&state));
        Ok(Self { state, routes })
    }

    /// Answers a request of the window.
    pub async fn handle(&self, request: Request<Bytes>) -> Response<Body> {
        let path = request.uri().path();
        if path == "/device" || path.starts_with("/device/") {
            let Ok(response) = self.routes.clone().oneshot(request.map(Body::from)).await;
            return response;
        }
        self.state.forward(request).await
    }
}
