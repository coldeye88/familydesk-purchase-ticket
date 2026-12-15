//! Binary entry point: configuration, pool, logging, listener.

use hello_axum::config::Config;
use hello_axum::state::AppState;
use hello_axum::{app, init_tracing};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // FR-019: configuration comes from the environment and fails fast when incomplete.
    let config = Config::from_env()?;

    init_tracing(&config.log_filter);

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await?;

    let router = app(AppState::new(pool, &config));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    tracing::info!(address = %listener.local_addr()?, "listening");

    axum::serve(listener, router).await?;
    Ok(())
}
