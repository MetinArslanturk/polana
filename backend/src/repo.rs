//! Repository layer: all SQL lives here (compile-time-checked via `sqlx` macros).

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::error::AppResult;
use crate::models::{Bet, Market};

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

/// A user's bet history, newest first.
pub async fn list_user_bets(db: &PgPool, wallet: &str) -> AppResult<Vec<Bet>> {
    let bets = sqlx::query_as!(
        Bet,
        r#"
        SELECT id, market_id, side, amount, status, tx_sig, created_at
        FROM bets
        WHERE wallet = $1
        ORDER BY created_at DESC
        "#,
        wallet
    )
    .fetch_all(db)
    .await?;
    Ok(bets)
}

/// All known market ids (for the sync task to refresh from chain).
pub async fn list_market_ids(db: &PgPool) -> AppResult<Vec<i64>> {
    let rows = sqlx::query!("SELECT market_id FROM markets").fetch_all(db).await?;
    Ok(rows.into_iter().map(|r| r.market_id).collect())
}

/// Overwrite the derived-cache columns of a market from confirmed chain state.
/// Leaves app-data columns (title/description/category/image_url) untouched.
pub async fn update_market_cache(
    db: &PgPool,
    market_id: i64,
    status: &str,
    yes_pool: i64,
    no_pool: i64,
    winning_side: Option<&str>,
    resolve_ts: Option<i64>,
) -> AppResult<()> {
    sqlx::query!(
        r#"
        UPDATE markets
        SET status = $2, yes_pool = $3, no_pool = $4, winning_side = $5, resolve_ts = $6
        WHERE market_id = $1
        "#,
        market_id,
        status,
        yes_pool,
        no_pool,
        winning_side,
        resolve_ts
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

/// Return the next available market id (max existing + 1, or 1 if no markets).
pub async fn next_market_id(db: &PgPool) -> AppResult<i64> {
    use sqlx::Row;
    let row = sqlx::query("SELECT COALESCE(MAX(market_id), 0) + 1 FROM markets")
        .fetch_one(db)
        .await?;
    Ok(row.get::<i64, _>(0))
}

/// Immediately increment the YES or NO pool for a market in the cache after a
/// confirmed bet (the sync task will reconcile again from chain within 5 s).
pub async fn increment_market_pool(
    db: &PgPool,
    market_id: i64,
    side: &str,
    amount: i64,
) -> AppResult<()> {
    if side == "YES" {
        sqlx::query("UPDATE markets SET yes_pool = yes_pool + $1 WHERE market_id = $2")
            .bind(amount)
            .bind(market_id)
            .execute(db)
            .await?;
    } else {
        sqlx::query("UPDATE markets SET no_pool = no_pool + $1 WHERE market_id = $2")
            .bind(amount)
            .bind(market_id)
            .execute(db)
            .await?;
    }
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
