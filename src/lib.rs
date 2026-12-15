//! FamilyDesk backend — family purchase request ticketing system (MVP).
//!
//! Layering: `api` (HTTP) → `domain` (rules) → `db` (persistence). The ticket lifecycle
//! lives in exactly one place, [`domain::transition`] (FR-010).

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod state;

use axum::Router;
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Build the application router.
pub fn app(state: AppState) -> Router {
    api::router(state)
}

/// Install the JSON `tracing` subscriber.
///
/// Call once, before serving. `log_filter` is a standard `EnvFilter` directive such as
/// `info` or `hello_axum=debug,tower_http=info`.
pub fn init_tracing(log_filter: &str) {
    let filter = EnvFilter::try_new(log_filter).unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .with_current_span(true)
        .with_span_list(false)
        .init();
}
