//! Polana backend entrypoint.
//!
//! Phase 2: layered Axum app (routes → handlers → repo + auth) over Postgres,
//! with SIWS→JWT auth and read-only market endpoints. See CLAUDE.md §6.

mod auth;
mod chain;
mod config;
mod db;
mod error;
mod models;
mod repo;
mod routes;
mod state;
mod sync;

use std::collections::HashSet;
use std::sync::Arc;

use config::Config;
use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let config = Config::from_env()?;
    let db = db::connect_and_migrate(&config.database_url).await?;

    // Initialize the Solana operator if chain env is configured; otherwise the
    // API runs read-only. A failed connectivity check warns but doesn't abort.
    let chain = match config.chain() {
        Some(chain_cfg) => {
            let client = chain::ChainClient::new(&chain_cfg)?;
            match client.health_check().await {
                Ok(()) => {
                    if let Err(e) = client.ensure_initialized().await {
                        tracing::warn!(error = %e, "program initialize skipped (deploy it, then restart)");
                    }
                }
                Err(e) => tracing::warn!(error = %e, "chain RPC not reachable at startup; operator endpoints will fail until it is"),
            }
            Some(Arc::new(client))
        }
        None => {
            tracing::warn!("no chain config (RPC_URL/PROGRAM_ID/OPERATOR_KEYPAIR); running read-only");
            None
        }
    };

    let state = AppState {
        db,
        jwt_secret: Arc::new(config.jwt_secret.clone()),
        admin_pubkeys: Arc::new(config.admin_pubkeys.iter().cloned().collect::<HashSet<_>>()),
        chain,
    };

    // Background task: mirror confirmed on-chain market state into the cache.
    if let Some(chain) = &state.chain {
        tokio::spawn(sync::run(
            chain.clone(),
            state.db.clone(),
            std::time::Duration::from_secs(5),
        ));
    }

    let app = routes::app(state);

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
