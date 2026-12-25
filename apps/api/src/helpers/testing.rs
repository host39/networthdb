//! Helpers for colocated route tests.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use networthdb_core::{Environment, LogLevel};
use networthdb_database::testing::TestDatabase;
use networthdb_database::{DbConfig, DbSsl};
use networthdb_security::AesSecretBox;
use rsauth::base64url::{decode, encode};
use rsauth::opaque::{Registration, generate_setup};
use rsauth::testing::Fakes;
use rsauth::{AuthConfig, RsAuth};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::config::AppConfig;
use crate::{AppDependencies, create_app};

const SETUP_TOKEN: &str = "a-long-enough-setup-token";
const SECRET_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

/// Local config whose database is unreachable (port 1), so readiness reports `down`.
pub fn config() -> AppConfig {
    AppConfig {
        environment: Environment::Local,
        host: "127.0.0.1".to_owned(),
        port: 3000,
        log_level: LogLevel::Error,
        program_time_zone: jiff::tz::TimeZone::UTC,
        auth: AuthConfig::parse(&auth_vars(Fakes::SETUP)).expect("valid auth config"),
        secrets: AesSecretBox::parse(SECRET_KEY).expect("valid key"),
        thunderbird: None,
        auto_migrate: false,
        cors_allowed_origins: Vec::new(),
        db: DbConfig {
            host: "127.0.0.1".to_owned(),
            port: 1,
            database: "test".to_owned(),
            username: "postgres".to_owned(),
            password: "postgres".to_owned(),
            ssl: DbSsl::Disabled,
            pool_max: 1,
            connection_timeout: Duration::from_millis(500),
        },
    }
}

fn auth_vars(opaque_setup: &str) -> HashMap<String, String> {
    [
        ("AUTH_OPAQUE_SETUP", opaque_setup),
        (
            "AUTH_ENCRYPTION_KEY",
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        ),
        ("AUTH_PUBLIC_URL", "http://localhost:3000"),
        ("AUTH_SETUP_TOKEN", SETUP_TOKEN),
        ("AUTH_REGISTRATION", "open"),
        ("AUTH_ACCESS_TOKENS", "true"),
        ("AUTH_VAULT", "true"),
    ]
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .into()
}

/// The app on rsauth's in-memory fakes, for tests without Postgres.
pub async fn app_with(config: AppConfig) -> Router {
    let auth = RsAuth::builder()
        .ports(Fakes::new().ports())
        .config(config.auth.clone())
        .build()
        .await
        .expect("rsauth starts");
    let db = networthdb_database::create_pool(&config.db);
    create_app(AppDependencies {
        config,
        db,
        vault: Arc::clone(auth.vault().expect("a vault")),
        auth,
        cards: networthdb_cards::load().expect("valid catalogs"),
    })
    .0
}

pub async fn app() -> Router {
    app_with(config()).await
}

/// The app as it is deployed, on a throwaway database.
pub struct Server {
    pub app: Router,
    pub database: TestDatabase,
}

impl Server {
    pub async fn start() -> Self {
        Self::start_with(config()).await
    }

    pub async fn start_with(config: AppConfig) -> Self {
        let database = TestDatabase::migrated().await;
        let auth = AuthConfig::parse(&auth_vars(&generate_setup())).expect("valid auth config");
        let auth = RsAuth::builder()
            .pool(database.pool.clone())
            .config(auth)
            .build()
            .await
            .expect("rsauth starts");
        let dependencies = AppDependencies {
            config,
            db: database.pool.clone(),
            vault: Arc::clone(auth.vault().expect("a vault")),
            auth,
            cards: networthdb_cards::load().expect("valid catalogs"),
        };
        let (app, jobs) = create_app(dependencies);
        tokio::spawn(jobs.run());
        Self { app, database }
    }

    /// Registers an account with rsauth's OPAQUE client and returns its session.
    pub async fn sign_up(&self, username: &str) -> Client {
        let anonymous = Client {
            app: self.app.clone(),
            token: String::new(),
        };
        let password = "correct horse battery";
        let (registration, request) = Registration::start(password).expect("starts");
        let started = anonymous
            .post(
                "/api/auth/opaque/register/start",
                json!({ "username": username, "registrationRequest": encode(&request) }),
            )
            .await
            .ok();
        let response = started["registrationResponse"].as_str().and_then(decode);
        let registered = registration
            .finish(password, &response.expect("response"))
            .expect("finishes");
        let finished = anonymous
            .post(
                "/api/auth/opaque/register/finish",
                json!({
                    "registration": started["registration"],
                    "displayName": username,
                    "setupToken": SETUP_TOKEN,
                    "registrationRecord": encode(&registered.upload),
                }),
            )
            .await
            .ok();
        Client {
            token: finished["token"].as_str().expect("token").to_owned(),
            ..anonymous
        }
    }
}

/// A signed-in caller.
#[derive(Clone)]
pub struct Client {
    app: Router,
    token: String,
}

impl Client {
    pub fn with_token(&self, token: String) -> Self {
        Self {
            app: self.app.clone(),
            token,
        }
    }

    /// The same person at another door.
    pub fn at(&self, app: Router) -> Self {
        Self {
            app,
            token: self.token.clone(),
        }
    }

    pub async fn get(&self, uri: &str) -> TestResponse {
        self.call("GET", uri, "application/json", Body::empty())
            .await
    }

    pub async fn delete(&self, uri: &str) -> TestResponse {
        self.call("DELETE", uri, "application/json", Body::empty())
            .await
    }

    pub async fn post(&self, uri: &str, body: Value) -> TestResponse {
        self.json("POST", uri, body).await
    }

    pub async fn json(&self, method: &str, uri: &str, body: Value) -> TestResponse {
        self.call(
            method,
            uri,
            "application/json",
            Body::from(body.to_string()),
        )
        .await
    }

    pub async fn call(&self, method: &str, uri: &str, kind: &str, body: Body) -> TestResponse {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", kind);
        if !self.token.is_empty() {
            request = request.header("authorization", format!("Bearer {}", self.token));
        }
        send(self.app.clone(), request.body(body).expect("request")).await
    }
}

pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
    pub bytes: Vec<u8>,
}

impl TestResponse {
    /// The `data` of a success, or its whole body when it is a list.
    pub fn ok(mut self) -> Value {
        assert!(self.status.is_success(), "{} {}", self.status, self.body);
        match self.body.get_mut("data") {
            Some(data) => data.take(),
            None => self.body,
        }
    }

    pub fn refused(self, status: StatusCode, code: &str) {
        assert_eq!(
            (self.status, &self.body["code"]),
            (status, &json!(code)),
            "{}",
            self.body
        );
    }
}

pub async fn send(app: Router, request: Request<Body>) -> TestResponse {
    let response = app.oneshot(request).await.expect("infallible router");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    TestResponse {
        status,
        headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        bytes: bytes.to_vec(),
    }
}

pub async fn get(app: Router, uri: &str) -> TestResponse {
    let request = Request::builder()
        .uri(uri)
        .body(Body::empty())
        .expect("request");
    send(app, request).await
}
