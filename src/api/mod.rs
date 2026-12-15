//! HTTP layer: router assembly and handlers (T022).
//!
//! Every route lives under `/api/v1` except the public `/healthz` probe.

pub mod auth;
pub mod dto;
pub mod tickets;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Router, http};
use serde_json::{Value, json};
use tower_http::trace::TraceLayer;

use crate::state::AppState;

/// Assemble the application router.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .nest("/api/v1", api_v1())
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &http::Request<_>| {
                    tracing::info_span!(
                        "http",
                        method = %request.method(),
                        uri = %request.uri().path(),
                    )
                })
                .on_failure(
                    |error: tower_http::classify::ServerErrorsFailureClass,
                     _latency: std::time::Duration,
                     _span: &tracing::Span| {
                        tracing::error!(%error, "request failed");
                    },
                ),
        )
        .with_state(state)
}

/// All feature routes (T031). Phases 4–6 add more.
fn api_v1() -> Router<AppState> {
    Router::new().merge(auth::routes()).merge(tickets::routes())
}

/// Readiness probe: `200` when the database answers, `503` otherwise.
async fn healthz(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(json!({ "status": "ok", "database": "ok" })),
        ),
        Err(error) => {
            tracing::error!(%error, "healthz: database unreachable");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "error": {
                        "code": "INTERNAL_ERROR",
                        "message": "database unavailable"
                    }
                })),
            )
        }
    }
}
