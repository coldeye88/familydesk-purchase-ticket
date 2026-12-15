//! Shared application state handed to every handler.
//!
//! Phase 1 stub. Phase 2 (T012) replaces this with
//! `AppState { pool: PgPool, jwt_secret: Arc<EncodingKey>, token_ttl: Duration }`.

/// Application state shared by all handlers.
#[derive(Clone, Default)]
pub struct AppState;
