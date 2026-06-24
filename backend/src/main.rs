//! Polana backend entrypoint.
//!
//! Phase 0: an Axum "hello" server with a health endpoint and env-based config.
//! Layered structure (routes → handlers → services → repositories + chain) grows
//! from here as later phases land — see CLAUDE.md §6.

mod config;
mod error;
mod routes;

use config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let config = Config::from_env()?;
    let app = routes::app();

    let listener = tokio::net::TcpListener::bind(config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "polana-backend listening");

    axum::serve(listener, app).await?;
    Ok(())
}

/// Initialize tracing. Honors `RUST_LOG`; defaults to `info` for our crate.
fn init_tracing() {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("polana_backend=info,tower_http=info"));

    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer())
        .init();
}
