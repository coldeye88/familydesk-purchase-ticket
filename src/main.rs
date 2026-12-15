//! Binary entry point: logging, state, listener.

use hello_axum::{app, state::AppState};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    // Phase 2 (T011, T012) replaces this with `Config::from_env()` and a real `AppState`
    // holding the PgPool and JWT key.
    let router = app(AppState);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    tracing::info!("listening on {}", listener.local_addr()?);

    axum::serve(listener, router).await?;
    Ok(())
}
