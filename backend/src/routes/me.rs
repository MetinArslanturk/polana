//! Authenticated user endpoints: identity and claim-my-position.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::Serialize;
use serde_json::{json, Value};

use crate::auth::AuthUser;
use crate::chain::parse_pubkey;
use crate::error::{AppError, AppResult};
use crate::models::BetDto;
use crate::repo;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/me", get(me))
        .route("/me/balance", get(balance))
        .route("/me/positions", get(positions))
        .route("/me/bets", get(bets))
        .route("/me/claim/:market_id", post(claim))
}

/// `GET /me` (auth) — the caller's wallet and admin flag.
async fn me(State(state): State<AppState>, AuthUser(wallet): AuthUser) -> Json<Value> {
    let is_admin = state.is_admin(&wallet);
    Json(json!({ "wallet": wallet, "is_admin": is_admin }))
}

/// `GET /me/balance` (auth) — Polana unstaked balance + native wallet balance (lamports, strings).
async fn balance(State(state): State<AppState>, AuthUser(wallet): AuthUser) -> AppResult<Json<Value>> {
    let chain = state.require_chain()?;
    let user = parse_pubkey(&wallet)?;
    let (polana_balance, wallet_balance) = tokio::join!(
        chain.get_user_balance(&user),
        chain.get_native_balance(&user),
    );
    let polana = polana_balance.map_err(AppError::Internal)?.map(|b| b.balance).unwrap_or(0);
    let wallet = wallet_balance.map_err(AppError::Internal)?;
    Ok(Json(json!({ "balance": polana.to_string(), "wallet_balance": wallet.to_string() })))
}

#[derive(Serialize)]
struct PositionDto {
    market_id: i64,
    yes_amount: String,
    no_amount: String,
}

/// `GET /me/positions` (auth) — the caller's open on-chain positions across known markets.
async fn positions(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
) -> AppResult<Json<Vec<PositionDto>>> {
    let chain = state.require_chain()?;
    let user = parse_pubkey(&wallet)?;

    let mut out = Vec::new();
    for market_id in repo::list_market_ids(&state.db).await? {
        let Ok(id) = u64::try_from(market_id) else { continue };
        if let Some(p) = chain.get_position(id, &user).await.map_err(AppError::Internal)? {
            out.push(PositionDto {
                market_id,
                yes_amount: p.yes_amount.to_string(),
                no_amount: p.no_amount.to_string(),
            });
        }
    }
    Ok(Json(out))
}

/// `GET /me/bets` (auth) — the caller's bet history from the cache.
async fn bets(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
) -> AppResult<Json<Vec<BetDto>>> {
    let rows = repo::list_user_bets(&state.db, &wallet).await?;
    Ok(Json(rows.into_iter().map(BetDto::from).collect()))
}

#[derive(Serialize)]
struct TxResponse {
    tx_sig: String,
}

/// `POST /me/claim/:market_id` (auth) — operator settles the caller's winning
/// position, crediting their on-chain balance and closing the position.
async fn claim(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Path(market_id): Path<i64>,
) -> AppResult<Json<TxResponse>> {
    let chain = state.require_chain()?;
    let user = parse_pubkey(&wallet)?;
    let market_id = u64::try_from(market_id)
        .map_err(|_| AppError::BadRequest("market_id must be non-negative".into()))?;

    let ix = chain.claim_ix(&user, market_id);
    let tx_sig = chain.submit(&[ix]).await.map_err(AppError::Internal)?;
    Ok(Json(TxResponse { tx_sig }))
}
