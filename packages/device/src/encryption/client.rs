//! The routes of the server that an encrypted account needs, for one signed-in person.

use std::sync::{Arc, PoisonError, RwLock};

use axum::body::Bytes;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderName, HeaderValue, Method, Request, StatusCode};
use http_body_util::BodyExt;
use networthdb_contracts::{
    DetailsResponse, EncryptionStatus, ErrorResponse, ListResponse, PlainSources, SealedChange,
    SealedRecord, WriteSealedRequest, WrittenSealed,
};
use networthdb_core::DomainError;
use rsauth::vault::{Change, Disable, Header, NewVault, RetiredKey, Rotation};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use crate::error::DeviceError;
use crate::remote::Remote;

const JSON: &str = "application/json";
const KEY_ID: HeaderName = HeaderName::from_static("x-key-id");
/// Stands between the parts of a form. No content has it: it is random.
const EDGE: &str = "networthdb-form";

type Answer<T> = Result<T, DeviceError>;

#[derive(Clone)]
pub struct Client {
    pub remote: Arc<Remote>,
    pub server: Url,
    /// The session of the window, `Bearer …`.
    token: Arc<RwLock<HeaderValue>>,
}

/// What the server knows about a vault beside what is sealed.
#[derive(Debug)]
pub struct Vault {
    pub header: Header,
    pub stale: Vec<String>,
}

impl Client {
    pub fn new(remote: Arc<Remote>, server: Url, token: HeaderValue) -> Self {
        Self {
            remote,
            server,
            token: Arc::new(RwLock::new(token)),
        }
    }

    pub fn token(&self) -> HeaderValue {
        let token = self.token.read().unwrap_or_else(PoisonError::into_inner);
        token.clone()
    }

    pub fn set_token(&self, token: HeaderValue) {
        *self.token.write().unwrap_or_else(PoisonError::into_inner) = token;
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        kind: &str,
        kid: Option<&str>,
        body: Vec<u8>,
    ) -> Answer<(Option<String>, Bytes)> {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(AUTHORIZATION, self.token())
            .header(CONTENT_TYPE, kind);
        if let Some(kid) = kid {
            request = request.header(KEY_ID, kid);
        }
        let request = request
            .body(Bytes::from(body))
            .map_err(|error| DomainError::internal("device.request.invalid", error))?;
        let response = self.remote.send(&self.server, request).await?;
        let (parts, body) = response.into_parts();
        let body = body
            .collect()
            .await
            .map_err(|error| DeviceError::Unreachable(error.to_string()))?
            .to_bytes();
        if parts.status.is_success() {
            let kid = parts.headers.get(KEY_ID);
            let kid = kid.and_then(|kid| kid.to_str().ok()).map(str::to_owned);
            return Ok((kid, body));
        }
        let error = serde_json::from_slice::<ErrorResponse>(&body)
            .unwrap_or_else(|_| ErrorResponse::new("The server refused.", "SERVER_REFUSED"));
        Err(DeviceError::Refused(parts.status, Box::new(error)))
    }

    async fn details<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &impl Serialize,
    ) -> Answer<T> {
        let body = serde_json::to_vec(body).map_err(unreadable)?;
        let (_, body) = self.send(method, path, JSON, None, body).await?;
        let details: DetailsResponse<T> = serde_json::from_slice(&body).map_err(unreadable)?;
        Ok(details.data)
    }

    async fn command(&self, method: Method, path: &str, body: &impl Serialize) -> Answer<()> {
        let body = serde_json::to_vec(body).map_err(unreadable)?;
        self.send(method, path, JSON, None, body).await.map(|_| ())
    }

    /// The id of the person.
    pub async fn who(&self) -> Answer<Uuid> {
        let user: Value = self
            .details(Method::GET, "/api/auth/me", &json!(null))
            .await?;
        let id = user["id"].as_str().and_then(|id| id.parse().ok());
        Ok(id.ok_or_else(|| unreadable("no id"))?)
    }

    pub async fn status(&self) -> Answer<EncryptionStatus> {
        self.details(Method::GET, "/api/v1/encryption", &json!(null))
            .await
    }

    /// `None` when the account has no vault.
    pub async fn vault(&self) -> Answer<Option<Vault>> {
        let vault: Answer<Value> = self
            .details(Method::GET, "/api/auth/vault", &json!(null))
            .await;
        let vault = match vault {
            Ok(vault) => vault,
            Err(error) if error.has_code("VAULT_MISSING") => return Ok(None),
            Err(error) => return Err(error),
        };
        let stale = vault["slots"].as_array().into_iter().flatten();
        let stale = stale
            .filter(|slot| slot["stale"] == json!(true))
            .filter_map(|slot| slot["id"].as_str().map(str::to_owned))
            .collect();
        let header = serde_json::from_value(vault).map_err(unreadable)?;
        Ok(Some(Vault { header, stale }))
    }

    /// The epoch of a new vault.
    pub async fn next_epoch(&self) -> Answer<i64> {
        let next: Value = self
            .details(Method::GET, "/api/auth/vault/next", &json!(null))
            .await?;
        Ok(next["epoch"]
            .as_i64()
            .ok_or_else(|| unreadable("no epoch"))?)
    }

    pub async fn retired(&self) -> Answer<Vec<RetiredKey>> {
        let path = "/api/auth/vault/retired";
        let (_, body) = self.send(Method::GET, path, JSON, None, Vec::new()).await?;
        let list: ListResponse<RetiredKey> = serde_json::from_slice(&body).map_err(unreadable)?;
        Ok(list.items)
    }

    pub async fn create(&self, vault: &NewVault) -> Answer<()> {
        self.command(Method::POST, "/api/auth/vault", vault).await
    }

    pub async fn change(&self, change: &Change) -> Answer<()> {
        self.command(Method::PATCH, "/api/auth/vault", change).await
    }

    pub async fn rotate(&self, rotation: &Rotation) -> Answer<()> {
        self.command(Method::POST, "/api/auth/vault/rotate", rotation)
            .await
    }

    pub async fn used(&self, way: &str) -> Answer<()> {
        let path = format!("/api/auth/vault/slots/{way}/used");
        self.command(Method::POST, &path, &json!({})).await
    }

    /// Whether the server would delete the vault. Asked before anything is signed, since a signed
    /// end cannot be taken back.
    pub async fn check_disable(&self) -> Answer<()> {
        let path = "/api/auth/vault/disable";
        let sent = self.send(Method::GET, path, JSON, None, Vec::new());
        sent.await.map(|_| ())
    }

    pub async fn disable(&self, disable: &Disable) -> Answer<()> {
        self.command(Method::POST, "/api/v1/encryption/disable", disable)
            .await
    }

    pub async fn records(&self, after: i64) -> Answer<Vec<SealedRecord>> {
        let path = format!("/api/v1/encryption/records?after={after}");
        let (_, body) = self
            .send(Method::GET, &path, JSON, None, Vec::new())
            .await?;
        let list: ListResponse<SealedRecord> = serde_json::from_slice(&body).map_err(unreadable)?;
        Ok(list.items)
    }

    pub async fn write(&self, changes: Vec<SealedChange>) -> Answer<Vec<Option<i64>>> {
        let path = "/api/v1/encryption/records";
        let count = changes.len();
        let body = WriteSealedRequest { changes };
        let written: WrittenSealed = self.details(Method::POST, path, &body).await?;
        if written.versions.len() != count {
            return Err(unreadable("another number of versions").into());
        }
        Ok(written.versions)
    }

    /// The key of the file and the file.
    pub async fn file(&self, id: Uuid) -> Answer<(String, Bytes)> {
        let path = format!("/api/v1/encryption/files/{id}");
        let (kid, body) = self
            .send(Method::GET, &path, JSON, None, Vec::new())
            .await?;
        Ok((kid.ok_or_else(|| unreadable("no key id"))?, body))
    }

    pub async fn put_file(&self, id: Uuid, kid: &str, sealed: Vec<u8>) -> Answer<()> {
        let path = format!("/api/v1/encryption/files/{id}");
        let kind = "application/octet-stream";
        let sent = self.send(Method::PUT, &path, kind, Some(kid), sealed);
        sent.await.map(|_| ())
    }

    pub async fn delete_file(&self, id: Uuid) -> Answer<()> {
        let path = format!("/api/v1/encryption/files/{id}");
        self.command(Method::DELETE, &path, &json!(null)).await
    }

    pub async fn seal(&self) -> Answer<PlainSources> {
        self.details(Method::POST, "/api/v1/encryption/seal", &json!({}))
            .await
    }

    pub async fn cancel_seal(&self) -> Answer<()> {
        self.command(Method::DELETE, "/api/v1/encryption/seal", &json!(null))
            .await
    }

    pub async fn finish_seal(&self) -> Answer<()> {
        self.command(Method::POST, "/api/v1/encryption/seal/finish", &json!({}))
            .await
    }

    /// Everything in plaintext, as a backup.
    pub async fn export(&self, password: &str) -> Answer<Vec<u8>> {
        let body = json!({ "password": password }).to_string().into_bytes();
        let path = "/api/v1/backup/export";
        let (_, body) = self.send(Method::POST, path, JSON, None, body).await?;
        Ok(body.into())
    }

    pub async fn open(
        &self,
        version: i64,
        password: &str,
        sources: &PlainSources,
        backup: &[u8],
    ) -> Answer<()> {
        let sources = serde_json::to_string(sources).map_err(unreadable)?;
        let edge = format!("{EDGE}-{}", Uuid::new_v4());
        let mut form = Vec::with_capacity(backup.len() + sources.len() + 1000);
        for (name, value) in [
            ("version", version.to_string().as_str()),
            ("password", password),
            ("sources", &sources),
        ] {
            let head = format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n");
            form.extend(format!("--{edge}\r\n{head}{value}\r\n").bytes());
        }
        let head = "Content-Disposition: form-data; name=\"file\"; filename=\"backup.zip\"";
        form.extend(format!("--{edge}\r\n{head}\r\n\r\n").bytes());
        form.extend_from_slice(backup);
        form.extend(format!("\r\n--{edge}--\r\n").bytes());
        let kind = format!("multipart/form-data; boundary={edge}");
        let path = "/api/v1/encryption/open";
        let sent = self.send(Method::POST, path, &kind, None, form);
        sent.await.map(|_| ())
    }

    pub async fn cancel_open(&self) -> Answer<()> {
        self.command(Method::DELETE, "/api/v1/encryption/open", &json!(null))
            .await
    }
}

fn unreadable(error: impl std::fmt::Display) -> DomainError {
    DomainError::internal("device.answer.unreadable", error.to_string())
}

impl DeviceError {
    pub fn has_code(&self, code: &str) -> bool {
        match self {
            Self::Refused(_, body) => body.code.as_deref() == Some(code),
            Self::Domain(error) => error.code() == code,
            _ => false,
        }
    }

    /// The session is over.
    pub fn is_signed_out(&self) -> bool {
        matches!(self, Self::Refused(StatusCode::UNAUTHORIZED, _))
    }
}
