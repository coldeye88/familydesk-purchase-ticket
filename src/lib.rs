//! FamilyDesk backend — family purchase request ticketing system (MVP).
//!
//! Layering: `api` (HTTP) → `domain` (rules) → `db` (persistence). The ticket lifecycle
//! lives in exactly one place, [`domain::transition`] (FR-010).
//!
//! This crate is a Phase 1 skeleton: modules are declared and the router is empty. Later
//! phases fill them in.

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod state;

use axum::Router;

use crate::state::AppState;

/// Build the application router.
///
/// Phase 2 (T022) wires the `/api/v1` routes, tracing middleware, and `/healthz` in here.
pub fn app(state: AppState) -> Router {
    api::router(state)
}
