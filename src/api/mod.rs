//! HTTP layer: router assembly and handlers.
//!
//! Phase 1 stub — [`router`] returns an empty `Router`. Phase 2 (T022) adds `/api/v1`,
//! tracing middleware, and `/healthz`.

pub mod auth;
pub mod dto;
pub mod tickets;

use axum::Router;

use crate::state::AppState;

/// Assemble the application router.
pub fn router(_state: AppState) -> Router {
    Router::new()
}
