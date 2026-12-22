//! What the Linux and Android apps do outside their window.
//!
//! The window shows the web app, and every request of it comes to [`Device::handle`]. Requests
//! under `/device` are answered here. For an encrypted account that is unlocked, those for its
//! books are answered from the encrypted database on the device. All others go to the server the
//! person connected to.

mod encryption;
mod error;
mod profile;
mod remote;
mod routes;
mod secrets;
mod store;

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Request, Response};
use networthdb_middleware::{method_not_allowed, not_found};
use tokio::sync::RwLock;
use tower::ServiceExt;

use crate::encryption::Encryption;
pub use crate::error::{DeviceError, StartError};
use crate::profile::{JsonFile, Profile, private_folder};
use crate::remote::Remote;
pub use crate::secrets::{MemoryStore, SecretStore};

/// What the app that runs this is.
#[derive(Clone)]
pub struct Options {
    /// The app's own folder. Nobody else may read it.
    pub folder: PathBuf,
    /// How the app names itself to the server, for the list of sessions.
    pub name: &'static str,
    /// Where the key of an encrypted account stays between two starts.
    pub secrets: Arc<dyn SecretStore>,
    /// The folder with the Thunderbird profiles of the person.
    pub mail_folder: Option<PathBuf>,
}

#[derive(Clone)]
pub struct Device {
    state: Arc<State>,
    routes: Router,
}

struct State {
    remote: Arc<Remote>,
    encryption: Arc<Encryption>,
    file: JsonFile<Profile>,
    profile: RwLock<Profile>,
}

impl Device {
    pub fn open(options: Options) -> Result<Self, StartError> {
        let Options {
            folder,
            name,
            secrets,
            mail_folder,
        } = options;
        let accounts = folder.join("accounts");
        private_folder(&folder)?;
        private_folder(&accounts)?;
        let file = JsonFile::new(folder.join("device.json"));
        let remote = Arc::new(Remote::new(name)?);
        let encryption = Encryption::new(Arc::clone(&remote), secrets, accounts, mail_folder)?;
        let state = Arc::new(State {
            remote,
            encryption: Arc::new(encryption),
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
        self.state.answer(request).await
    }
}
