//! Shared integration-test harness (research.md R3).
//!
//! PostgreSQL 17 runs on the VPS; this harness gives each `app()` call its own throwaway
//! schema so tests never collide. It needs only `CREATE` on the database, not `CREATEDB`.
//!
//! Each `app()` also serves the router on an ephemeral loopback port, so tests talk to the
//! real HTTP surface with `reqwest`.
//!
//! Usage:
//!
//! ```no_run
//! mod common;
//!
//! #[tokio::test]
//! async fn something() {
//!     let Some(app) = common::app().await else { return };
//!     let (status, body) = app
//!         .post_json("/api/v1/auth/login", None, serde_json::json!({
//!             "username": "bob",
//!             "password": "dev-password-bob",
//!         }))
//!         .await;
//!     assert_eq!(status, 200);
//! }
//! ```
//!
//! When `TEST_DATABASE_URL` is unset every test skips with a printed reason instead of
//! failing, so `cargo test` stays green on a machine with no database access.

#![allow(dead_code)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection, Executor, PgConnection, PgPool};

use hello_axum::auth::{jwt, password};
use hello_axum::config::Config;
use hello_axum::db::users;
use hello_axum::state::AppState;

/// Fixed signing key for tests. Never used outside them.
const TEST_JWT_SECRET: &str = "0123456789abcdef0123456789abcdef";

/// Monotonic counter so two `app()` calls in one process get different schemas.
static SCHEMA_SEQ: AtomicU64 = AtomicU64::new(0);

/// A running application instance: private schema, live HTTP server, HTTP client.
pub struct TestApp {
    /// Connection string with `search_path` pinned to this instance's schema.
    pub database_url: String,
    /// Pool already scoped to the schema.
    pub pool: PgPool,
    /// Configuration used to build the state.
    pub config: Config,
    /// The private schema name, e.g. `test_12345_1700000000000_0`.
    pub schema: String,
    /// `http://127.0.0.1:<port>` for the live server.
    pub base_url: String,
    /// Client used by the request helpers.
    pub client: reqwest::Client,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl TestApp {
    /// Build the application router for this instance.
    pub fn router(&self) -> axum::Router {
        hello_axum::app(AppState::new(self.pool.clone(), &self.config))
    }

    /// Log in over HTTP and return a bearer token. Panics on failure.
    pub async fn login(&self, username: &str, pwd: &str) -> String {
        let (status, body) = self
            .post_json(
                "/api/v1/auth/login",
                None,
                serde_json::json!({ "username": username, "password": pwd }),
            )
            .await;

        assert_eq!(status, 200, "login for `{username}` failed: {body}");

        body["token"]
            .as_str()
            .unwrap_or_else(|| panic!("login response has no token: {body}"))
            .to_owned()
    }

    /// Issue a token without going through HTTP, for tests that only need an identity.
    pub async fn token_for(&self, username: &str) -> String {
        let credentials = users::find_by_username(&self.pool, username)
            .await
            .expect("database error")
            .unwrap_or_else(|| panic!("no seeded user named `{username}`"));

        jwt::issue_token(
            credentials.id,
            credentials.role,
            self.config.jwt_secret.as_bytes(),
            Duration::from_secs(3600),
        )
        .expect("issue token")
        .0
    }

    /// Verify a plaintext password against a seeded hash.
    pub async fn password_matches(&self, username: &str, pwd: &str) -> bool {
        match users::find_by_username(&self.pool, username).await {
            Ok(Some(credentials)) => {
                password::verify_password(&credentials.password_hash, pwd).unwrap_or(false)
            }
            _ => false,
        }
    }

    /// POST a JSON body, optionally authenticated.
    pub async fn post_json(
        &self,
        path: &str,
        token: Option<&str>,
        body: serde_json::Value,
    ) -> (u16, serde_json::Value) {
        let mut request = self
            .client
            .post(format!("{}{path}", self.base_url))
            .json(&body);

        if let Some(token) = token {
            request = request.bearer_auth(token);
        }

        self.finish(request.send().await).await
    }

    /// POST with no body, optionally authenticated.
    pub async fn post_empty(&self, path: &str, token: Option<&str>) -> (u16, serde_json::Value) {
        let mut request = self.client.post(format!("{}{path}", self.base_url));

        if let Some(token) = token {
            request = request.bearer_auth(token);
        }

        self.finish(request.send().await).await
    }

    /// GET a path, optionally authenticated.
    pub async fn get(&self, path: &str, token: Option<&str>) -> (u16, serde_json::Value) {
        let mut request = self.client.get(format!("{}{path}", self.base_url));

        if let Some(token) = token {
            request = request.bearer_auth(token);
        }

        self.finish(request.send().await).await
    }

    /// Turn a `reqwest` result into `(status, json)`.
    async fn finish(
        &self,
        result: Result<reqwest::Response, reqwest::Error>,
    ) -> (u16, serde_json::Value) {
        match result {
            Ok(response) => {
                let status = response.status().as_u16();
                let text = response.text().await.unwrap_or_default();
                let body = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
                (status, body)
            }
            Err(error) => panic!("request failed: {error}"),
        }
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        // Stop the server first (oneshot send is synchronous).
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }

        // `Drop` cannot be async, and `#[tokio::test]` runtimes are current-thread, so
        // `block_in_place` is unavailable. A dedicated thread with its own runtime drops
        // the schema synchronously and reliably.
        let database_url = self.database_url.clone();
        let schema = self.schema.clone();

        let _ = std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };

            runtime.block_on(async move {
                let Ok(mut conn) = PgConnection::connect(&database_url).await else {
                    return;
                };
                let _ = conn
                    .execute(format!("DROP SCHEMA IF EXISTS \"{schema}\" CASCADE").as_str())
                    .await;
            });
        })
        .join();
    }
}

/// Create an isolated application instance, or `None` when `TEST_DATABASE_URL` is unset.
///
/// The returned schema is dropped automatically when `TestApp` is dropped.
pub async fn app() -> Option<TestApp> {
    let base_url = match std::env::var("TEST_DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => url,
        _ => {
            eprintln!(
                "skipping: TEST_DATABASE_URL not set \
                 (see quickstart.md §2 for the .env layout)"
            );
            return None;
        }
    };

    let seq = SCHEMA_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let schema = format!("test_{}_{}_{}", std::process::id(), nanos, seq);

    let base_options: PgConnectOptions = base_url.parse().ok()?;

    // Create the schema on a plain admin connection.
    {
        let mut conn = PgConnection::connect(&base_url).await.ok()?;
        conn.execute(format!("CREATE SCHEMA \"{schema}\"").as_str())
            .await
            .ok()?;
    }

    // Every pooled connection runs with `search_path` pinned to the schema, so migrations
    // and unqualified SQL land in isolation.
    let options = base_options.options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .ok()?;

    sqlx::migrate!().run(&pool).await.ok()?;

    let config = Config::from_lookup(|key| match key {
        "DATABASE_URL" => Some(base_url.clone()),
        "JWT_SECRET" => Some(TEST_JWT_SECRET.to_owned()),
        _ => None,
    })
    .ok()?;

    // Serve the real router on an ephemeral loopback port.
    let router = hello_axum::app(AppState::new(pool.clone(), &config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.ok()?;
    let address = listener.local_addr().ok()?;
    let (shutdown, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    let database_url = scoped_url(&base_url, &schema);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .ok()?;

    Some(TestApp {
        database_url,
        pool,
        config,
        schema,
        base_url: format!("http://{address}"),
        client,
        shutdown: Some(shutdown),
    })
}

/// Rewrite a connection URL so its `options` carry the schema `search_path`.
fn scoped_url(base_url: &str, schema: &str) -> String {
    let separator = if base_url.contains('?') { '&' } else { '?' };
    let encoded = format!("-c search_path={schema}")
        .replace(' ', "%20")
        .replace('=', "%3D");
    format!("{base_url}{separator}options={encoded}")
}
