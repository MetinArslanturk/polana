//! Repository layer: all SQL lives here (compile-time-checked via `sqlx` macros).

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::error::AppResult;
use crate::models::Market;

pub async fn list_markets(db: &PgPool) -> AppResult<Vec<Market>> {
    let markets = sqlx::query_as!(
        Market,
        r#"
        SELECT market_id, creator, title, description, category, image_url,
               status, yes_pool, no_pool, winning_side, lock_ts, resolve_ts, created_at
        FROM markets
        ORDER BY created_at DESC
        "#
    )
    .fetch_all(db)
    .await?;
    Ok(markets)
}

pub async fn get_market(db: &PgPool, market_id: i64) -> AppResult<Option<Market>> {
    let market = sqlx::query_as!(
        Market,
        r#"
        SELECT market_id, creator, title, description, category, image_url,
               status, yes_pool, no_pool, winning_side, lock_ts, resolve_ts, created_at
        FROM markets
        WHERE market_id = $1
        "#,
        market_id
    )
    .fetch_optional(db)
    .await?;
    Ok(market)
}

/// Insert the wallet if it's new (idempotent — called on successful login).
pub async fn upsert_user(db: &PgPool, wallet: &str) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO users (wallet) VALUES ($1) ON CONFLICT (wallet) DO NOTHING",
        wallet
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Store (or replace) the pending login nonce for a wallet.
pub async fn upsert_login_nonce(
    db: &PgPool,
    wallet: &str,
    nonce: &str,
    expires_at: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query!(
        r#"
        INSERT INTO login_nonces (wallet, nonce, expires_at)
        VALUES ($1, $2, $3)
        ON CONFLICT (wallet) DO UPDATE
            SET nonce = EXCLUDED.nonce, expires_at = EXCLUDED.expires_at
        "#,
        wallet,
        nonce,
        expires_at
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Insert a market's app data + initial cache row (admin create).
#[allow(clippy::too_many_arguments)]
pub async fn insert_market(
    db: &PgPool,
    market_id: i64,
    creator: &str,
    title: &str,
    description: Option<&str>,
    category: Option<&str>,
    image_url: Option<&str>,
    lock_ts: i64,
) -> AppResult<()> {
    sqlx::query!(
        r#"
        INSERT INTO markets (market_id, creator, title, description, category, image_url, status, lock_ts)
        VALUES ($1, $2, $3, $4, $5, $6, 'Open', $7)
        "#,
        market_id,
        creator,
        title,
        description,
        category,
        image_url,
        lock_ts
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_market_status(db: &PgPool, market_id: i64, status: &str) -> AppResult<()> {
    sqlx::query!(
        "UPDATE markets SET status = $2 WHERE market_id = $1",
        market_id,
        status
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_market_resolved(
    db: &PgPool,
    market_id: i64,
    winning_side: &str,
    resolve_ts: i64,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE markets SET status = 'Resolved', winning_side = $2, resolve_ts = $3 WHERE market_id = $1",
        market_id,
        winning_side,
        resolve_ts
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Record a submitted bet (status starts 'confirmed' since `submit` waits for
/// confirmation; the sync task will reconcile pools from chain).
#[allow(clippy::too_many_arguments)]
pub async fn insert_bet(
    db: &PgPool,
    wallet: &str,
    market_id: i64,
    side: &str,
    amount: i64,
    nonce: i64,
    command_sig: &str,
    tx_sig: &str,
) -> AppResult<()> {
    sqlx::query!(
        r#"
        INSERT INTO bets (wallet, market_id, side, amount, nonce, command_sig, tx_sig, status)
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'confirmed')
        "#,
        wallet,
        market_id,
        side,
        amount,
        nonce,
        command_sig,
        tx_sig
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Atomically consume the pending nonce for a wallet (single-use challenge).
pub async fn take_login_nonce(
    db: &PgPool,
    wallet: &str,
) -> AppResult<Option<(String, DateTime<Utc>)>> {
    let row = sqlx::query!(
        "DELETE FROM login_nonces WHERE wallet = $1 RETURNING nonce, expires_at",
        wallet
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| (r.nonce, r.expires_at)))
}
