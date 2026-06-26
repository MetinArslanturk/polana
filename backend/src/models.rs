//! Database row structs and the API DTOs they map to.
//!
//! Money is stored as `BIGINT` (`i64` lamports). In JSON we serialize amounts as
//! **strings** so values above 2^53 survive JavaScript's number precision.

use chrono::{DateTime, Utc};
use serde::Serialize;

/// `markets` row (mirrors on-chain Market + UI fields).
#[derive(Debug)]
pub struct Market {
    pub market_id: i64,
    pub creator: String,
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub image_url: Option<String>,
    pub status: String,
    pub yes_pool: i64,
    pub no_pool: i64,
    pub winning_side: Option<String>,
    pub lock_ts: i64,
    pub resolve_ts: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct MarketDto {
    pub market_id: i64,
    pub creator: String,
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub image_url: Option<String>,
    pub status: String,
    pub yes_pool: String,
    pub no_pool: String,
    pub winning_side: Option<String>,
    pub lock_ts: i64,
    pub resolve_ts: Option<i64>,
    pub created_at: DateTime<Utc>,
}

/// `bets` row for a user's history.
#[derive(Debug)]
pub struct Bet {
    pub id: i64,
    pub market_id: i64,
    pub side: String,
    pub amount: i64,
    pub status: String,
    pub tx_sig: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct BetDto {
    pub id: i64,
    pub market_id: i64,
    pub side: String,
    pub amount: String,
    pub status: String,
    pub tx_sig: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl From<Bet> for BetDto {
    fn from(b: Bet) -> Self {
        Self {
            id: b.id,
            market_id: b.market_id,
            side: b.side,
            amount: b.amount.to_string(),
            status: b.status,
            tx_sig: b.tx_sig,
            created_at: b.created_at,
        }
    }
}

impl From<Market> for MarketDto {
    fn from(m: Market) -> Self {
        Self {
            market_id: m.market_id,
            creator: m.creator,
            title: m.title,
            description: m.description,
            category: m.category,
            image_url: m.image_url,
            status: m.status,
            yes_pool: m.yes_pool.to_string(),
            no_pool: m.no_pool.to_string(),
            winning_side: m.winning_side,
            lock_ts: m.lock_ts,
            resolve_ts: m.resolve_ts,
            created_at: m.created_at,
        }
    }
}
