//! Background sync task (CLAUDE.md §6): the chain is the source of truth, Postgres
//! mirrors it. On an interval, refresh each known market's derived-cache columns
//! (status, pools, winning side, resolve time) from confirmed on-chain state.
//!
//! App-data columns (title/description/…) are owned by the admin create endpoint
//! and never touched here.

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;

use crate::chain::{side_to_str, ChainClient};
use crate::repo;
use polana::state::MarketStatus;

fn status_to_str(status: MarketStatus) -> &'static str {
    match status {
        MarketStatus::Open => "Open",
        MarketStatus::Locked => "Locked",
        MarketStatus::Resolved => "Resolved",
    }
}

/// Spawn-friendly loop. Runs until the process exits.
pub async fn run(chain: Arc<ChainClient>, db: PgPool, interval: Duration) {
    let mut ticker = tokio::time::interval(interval);
    tracing::info!(period_secs = interval.as_secs(), "market sync task started");
    loop {
        ticker.tick().await;
        if let Err(e) = sync_markets(&chain, &db).await {
            tracing::warn!(error = %e, "market sync tick failed");
        }
    }
}

async fn sync_markets(chain: &ChainClient, db: &PgPool) -> anyhow::Result<()> {
    for market_id in repo::list_market_ids(db).await? {
        let Ok(id) = u64::try_from(market_id) else {
            continue;
        };
        let Some(market) = chain.get_market(id).await? else {
            continue; // row exists in DB but not yet on chain
        };

        let status = status_to_str(market.status);
        let winning_side = market.winning_side.map(side_to_str);
        let resolve_ts = matches!(market.status, MarketStatus::Resolved).then_some(market.resolve_ts);

        repo::update_market_cache(
            db,
            market_id,
            status,
            market.yes_pool as i64,
            market.no_pool as i64,
            winning_side,
            resolve_ts,
        )
        .await?;
    }
    Ok(())
}
