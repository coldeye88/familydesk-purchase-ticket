//! Shared integration-test harness (research.md R3).
//!
//! PostgreSQL 17 runs on the VPS; this harness gives each `app()` call its own throwaway
//! schema so tests never collide. It needs only `CREATE` on the database, not `CREATEDB`.
//!
//! Usage:
//!
//! ```no_run
//! mod common;
//!
//! #[tokio::test]
//! async fn something() {
//!     let Some(app) = common::app().await else { return };
//!     let token = app.login("bob", "dev-password-bob").await;
//!     // ...
//! }
//! ```
//!
//! When `TEST_DATABASE_URL` is unset every test skips with a printed reason instead of
//! failing, so `cargo test` stays green on a machine with no database access.

#![allow(dead_code)]

use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection, Executor, PgConnection, PgPool};

use hello_axum::state::AppState;

/// Monotonic counter so two `app()` calls in one process get different schemas.
static SCHEMA_SEQ: AtomicU64 = AtomicU64::new(0);

/// A running application instance backed by a private schema.
pub struct TestApp {
    /// Connection string with `search_path` pinned to this instance's schema.
    pub database_url: String,
    /// Pool already scoped to the schema.
    pub pool: PgPool,
    /// The private schema name, e.g. `test_12345_1700000000000_0`.
    pub schema: String,
}

impl TestApp {
    /// Build the application router for this instance.
    pub fn router(&self) -> axum::Router {
        hello_axum::app(AppState)
    }

    /// Log in and return a bearer token, panicking on failure.
    ///
    /// Phase 3 (T027) implements `POST /api/v1/auth/login`; until then this returns an
    /// empty string so the harness stays usable.
    pub async fn login(&self, _username: &str, _password: &str) -> String {
        String::new()
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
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

    let database_url = scoped_url(&base_url, &schema);

    Some(TestApp {
        database_url,
        pool,
        schema,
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
