//! Admin-only endpoints: create / lock / resolve markets. The operator keypair
//! signs these on chain; the caller must be an admin wallet.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};

use crate::auth::AuthUser;
use crate::chain::{parse_pubkey, side_from_str, side_to_str};
use crate::error::{AppError, AppResult};
use crate::repo;
use crate::state::AppState;

#[derive(Serialize)]
struct CreateMarketResponse {
    tx_sig: String,
    market_id: i64,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/markets", post(create_market))
        .route("/admin/markets/:id/lock", post(lock_market))
        .route("/admin/markets/:id/resolve", post(resolve_market))
        .route("/admin/fees", get(get_fees))
        .route("/admin/fees/collect", post(collect_fees))
}

fn require_admin(state: &AppState, wallet: &str) -> AppResult<()> {
    if state.is_admin(wallet) {
        Ok(())
    } else {
        Err(AppError::Forbidden("admin only".into()))
    }
}

fn to_u64(market_id: i64) -> AppResult<u64> {
    u64::try_from(market_id).map_err(|_| AppError::BadRequest("market_id must be non-negative".into()))
}

#[derive(Serialize)]
struct TxResponse {
    tx_sig: String,
}

#[derive(Deserialize)]
struct CreateMarketRequest {
    /// If omitted, the backend assigns the next available id (max + 1).
    market_id: Option<i64>,
    lock_ts: i64,
    title: String,
    description: Option<String>,
    category: Option<String>,
    image_url: Option<String>,
}

async fn create_market(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Json(req): Json<CreateMarketRequest>,
) -> AppResult<Json<CreateMarketResponse>> {
    require_admin(&state, &wallet)?;
    let chain = state.require_chain()?;

    let market_id = match req.market_id {
        Some(id) => id,
        None => repo::next_market_id(&state.db).await?,
    };

    let ix = chain.create_market_ix(to_u64(market_id)?, req.lock_ts);
    let tx_sig = chain.submit(&[ix]).await.map_err(AppError::Internal)?;

    repo::insert_market(
        &state.db,
        market_id,
        &chain.operator_pubkey().to_string(),
        &req.title,
        req.description.as_deref(),
        req.category.as_deref(),
        req.image_url.as_deref(),
        req.lock_ts,
    )
    .await?;

    Ok(Json(CreateMarketResponse { tx_sig, market_id }))
}

async fn lock_market(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Path(market_id): Path<i64>,
) -> AppResult<Json<TxResponse>> {
    require_admin(&state, &wallet)?;
    let chain = state.require_chain()?;

    let ix = chain.lock_market_ix(to_u64(market_id)?);
    let tx_sig = chain.submit(&[ix]).await.map_err(AppError::Internal)?;
    repo::set_market_status(&state.db, market_id, "Locked").await?;

    Ok(Json(TxResponse { tx_sig }))
}

#[derive(Deserialize)]
struct ResolveRequest {
    winning_side: String,
}

async fn resolve_market(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Path(market_id): Path<i64>,
    Json(req): Json<ResolveRequest>,
) -> AppResult<Json<TxResponse>> {
    require_admin(&state, &wallet)?;
    let chain = state.require_chain()?;

    let side = side_from_str(&req.winning_side)
        .ok_or_else(|| AppError::BadRequest("winning_side must be YES or NO".into()))?;
    let ix = chain.resolve_market_ix(to_u64(market_id)?, side);
    let tx_sig = chain.submit(&[ix]).await.map_err(AppError::Internal)?;

    let now = chrono::Utc::now().timestamp();
    repo::set_market_resolved(&state.db, market_id, side_to_str(side), now).await?;

    Ok(Json(TxResponse { tx_sig }))
}

#[derive(Serialize)]
struct FeesResponse {
    /// Configured protocol fee in basis points.
    fee_bps: u16,
    /// Accrued-but-uncollected fees, in lamports (string; money is never a float).
    fees_accrued: String,
}

/// Read the on-chain protocol fee config (rate + accrued amount).
async fn get_fees(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
) -> AppResult<Json<FeesResponse>> {
    require_admin(&state, &wallet)?;
    let chain = state.require_chain()?;

    let config = chain
        .get_config()
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::ServiceUnavailable("program not initialized".into()))?;

    Ok(Json(FeesResponse {
        fee_bps: config.fee_bps,
        fees_accrued: config.fees_accrued.to_string(),
    }))
}

#[derive(Deserialize)]
struct CollectFeesRequest {
    /// Lamports to sweep (string). Must not exceed the accrued total.
    amount: String,
    /// Destination wallet (base58). Defaults to the operator wallet if omitted.
    recipient: Option<String>,
}

/// Sweep accrued protocol fees from the vault to a recipient (admin only).
async fn collect_fees(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Json(req): Json<CollectFeesRequest>,
) -> AppResult<Json<TxResponse>> {
    require_admin(&state, &wallet)?;
    let chain = state.require_chain()?;

    let amount: u64 = req
        .amount
        .parse()
        .map_err(|_| AppError::BadRequest("amount must be a u64 lamport string".into()))?;
    let recipient = match req.recipient.as_deref() {
        Some(r) => parse_pubkey(r)?,
        None => chain.operator_pubkey(),
    };

    let ix = chain.collect_fees_ix(&recipient, amount);
    let tx_sig = chain.submit(&[ix]).await.map_err(AppError::Internal)?;

    Ok(Json(TxResponse { tx_sig }))
}
