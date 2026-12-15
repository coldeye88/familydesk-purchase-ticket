//! Environment-derived configuration (T011, FR-019).
//!
//! Reads `DATABASE_URL` and `JWT_SECRET` from the process environment and fails fast when
//! either is missing or too weak. Values are never logged.

use std::env;

use thiserror::Error;

/// Minimum accepted `JWT_SECRET` length in bytes.
pub const MIN_JWT_SECRET_LEN: usize = 32;

/// 24 hours, the documented token lifetime.
pub const DEFAULT_TOKEN_TTL_SECS: u64 = 24 * 60 * 60;

/// Why configuration could not be loaded.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// A required variable is missing or blank.
    #[error("missing required environment variable `{0}`")]
    Missing(&'static str),

    /// The JWT secret is too short to be safe.
    #[error("`JWT_SECRET` must be at least {MIN_JWT_SECRET_LEN} bytes (got {actual})")]
    WeakJwtSecret {
        /// The length that was supplied.
        actual: usize,
    },

    /// The database URL could not be parsed.
    #[error("`DATABASE_URL` is not a valid connection string")]
    InvalidDatabaseUrl,
}

/// Everything the service needs from its environment.
#[derive(Clone)]
pub struct Config {
    /// PostgreSQL connection string.
    pub database_url: String,
    /// HS256 signing key. Never logged or serialised.
    pub jwt_secret: String,
    /// Token lifetime in seconds.
    pub token_ttl_secs: u64,
    /// `tracing` filter, e.g. `info`.
    pub log_filter: String,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("database_url", &"<redacted>")
            .field("jwt_secret", &"<redacted>")
            .field("token_ttl_secs", &self.token_ttl_secs)
            .field("log_filter", &self.log_filter)
            .finish()
    }
}

impl Config {
    /// Load configuration from the environment, reading a local `.env` first when present.
    ///
    /// The `.env` file is git-ignored and holds placeholders only in the repository.
    pub fn from_env() -> Result<Self, ConfigError> {
        // Best effort: a missing `.env` is normal in production.
        let _ = dotenvy::dotenv();

        Self::from_lookup(|key| env::var(key).ok())
    }

    /// Build configuration from an arbitrary lookup, so tests need no process globals.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let database_url = lookup("DATABASE_URL")
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::Missing("DATABASE_URL"))?;

        if database_url
            .parse::<sqlx::postgres::PgConnectOptions>()
            .is_err()
        {
            return Err(ConfigError::InvalidDatabaseUrl);
        }

        let jwt_secret = lookup("JWT_SECRET")
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::Missing("JWT_SECRET"))?;

        if jwt_secret.len() < MIN_JWT_SECRET_LEN {
            return Err(ConfigError::WeakJwtSecret {
                actual: jwt_secret.len(),
            });
        }

        let token_ttl_secs = lookup("JWT_TTL_SECS")
            .and_then(|value| value.trim().parse().ok())
            .filter(|secs| *secs > 0)
            .unwrap_or(DEFAULT_TOKEN_TTL_SECS);

        let log_filter = lookup("RUST_LOG")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "info".to_owned());

        Ok(Self {
            database_url,
            jwt_secret,
            token_ttl_secs,
            log_filter,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    const URL: &str = "postgres://u:p@localhost:5432/db";
    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn valid_environment_is_accepted() {
        let config = Config::from_lookup(lookup_from(&[
            ("DATABASE_URL", URL),
            ("JWT_SECRET", SECRET),
        ]))
        .expect("valid");

        assert_eq!(config.database_url, URL);
        assert_eq!(config.token_ttl_secs, DEFAULT_TOKEN_TTL_SECS);
        assert_eq!(config.log_filter, "info");
    }

    #[test]
    fn missing_database_url_is_refused() {
        let err = Config::from_lookup(lookup_from(&[("JWT_SECRET", SECRET)])).unwrap_err();
        assert!(matches!(err, ConfigError::Missing("DATABASE_URL")));
    }

    #[test]
    fn blank_database_url_is_refused() {
        let err = Config::from_lookup(lookup_from(&[
            ("DATABASE_URL", "   "),
            ("JWT_SECRET", SECRET),
        ]))
        .unwrap_err();
        assert!(matches!(err, ConfigError::Missing("DATABASE_URL")));
    }

    #[test]
    fn short_jwt_secret_is_refused() {
        let err = Config::from_lookup(lookup_from(&[
            ("DATABASE_URL", URL),
            ("JWT_SECRET", "short"),
        ]))
        .unwrap_err();
        assert!(matches!(err, ConfigError::WeakJwtSecret { actual: 5 }));
    }

    #[test]
    fn debug_output_redacts_secrets() {
        let config = Config::from_lookup(lookup_from(&[
            ("DATABASE_URL", URL),
            ("JWT_SECRET", SECRET),
        ]))
        .unwrap();

        let rendered = format!("{config:?}");
        assert!(!rendered.contains(SECRET), "{rendered}");
        assert!(!rendered.contains("u:p@"), "{rendered}");
        assert!(rendered.contains("<redacted>"));
    }
}
