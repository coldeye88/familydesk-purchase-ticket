//! Shared application state handed to every handler (T012).

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;

use crate::config::Config;

/// Application state shared by all handlers.
#[derive(Clone)]
pub struct AppState {
    /// PostgreSQL connection pool.
    pub pool: PgPool,
    /// HS256 signing key, shared as bytes so both the encoder and decoder can use it.
    pub jwt_secret: Arc<Vec<u8>>,
    /// Token lifetime.
    pub token_ttl: Duration,
}

impl AppState {
    /// Build state from a pool and configuration.
    pub fn new(pool: PgPool, config: &Config) -> Self {
        Self {
            pool,
            jwt_secret: Arc::new(config.jwt_secret.as_bytes().to_vec()),
            token_ttl: Duration::from_secs(config.token_ttl_secs),
        }
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("pool", &"<PgPool>")
            .field("jwt_secret", &"<redacted>")
            .field("token_ttl", &self.token_ttl)
            .finish()
    }
}
