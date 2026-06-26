//! Place-bet command flow (CLAUDE.md §4 hardened):
//!   1. `POST /bets/prepare` — backend reads the user's on-chain nonce and returns
//!      the exact command message to sign (+ nonce + expiry).
//!   2. `POST /bets` — backend re-checks the signature off-chain, then submits
//!      `[ed25519_verify, place_bet]` (operator-signed) so the program's on-chain
//!      check passes, and records the bet.

use axum::{extract::State, routing::post, Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::{self, AuthUser, COMMAND_TTL_SECS};
use crate::chain::{parse_pubkey, side_from_str, side_to_str};
use crate::error::{AppError, AppResult};
use crate::repo;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/bets/prepare", post(prepare))
        .route("/bets", post(submit))
}

fn parse_amount(s: &str) -> AppResult<u64> {
    s.parse::<u64>()
        .map_err(|_| AppError::BadRequest("amount must be a u64 string (lamports)".into()))
}

#[derive(Deserialize)]
struct PrepareRequest {
    market_id: i64,
    side: String,
    amount: String,
}

#[derive(Serialize)]
struct PrepareResponse {
    /// base58 of the canonical command bytes the wallet must sign.
    message: String,
    nonce: u64,
    expiry: i64,
}

async fn prepare(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Json(req): Json<PrepareRequest>,
) -> AppResult<Json<PrepareResponse>> {
    let chain = state.require_chain()?;
    let user = parse_pubkey(&wallet)?;
    let side = side_from_str(&req.side)
        .ok_or_else(|| AppError::BadRequest("side must be YES or NO".into()))?;
    let amount = parse_amount(&req.amount)?;
    let market_id = u64::try_from(req.market_id)
        .map_err(|_| AppError::BadRequest("market_id must be non-negative".into()))?;

    let nonce = chain.get_user_nonce(&user).await.map_err(AppError::Internal)?;
    let expiry = chrono::Utc::now().timestamp() + COMMAND_TTL_SECS;
    let message = chain.bet_command_message(&user, market_id, side, amount, nonce, expiry);

    Ok(Json(PrepareResponse {
        message: bs58::encode(message).into_string(),
        nonce,
        expiry,
    }))
}

#[derive(Deserialize)]
struct SubmitRequest {
    market_id: i64,
    side: String,
    amount: String,
    nonce: u64,
    expiry: i64,
    /// base58 ed25519 signature over the prepared command message.
    signature: String,
}

#[derive(Serialize)]
struct SubmitResponse {
    tx_sig: String,
}

async fn submit(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Json(req): Json<SubmitRequest>,
) -> AppResult<Json<SubmitResponse>> {
    let chain = state.require_chain()?;
    let user = parse_pubkey(&wallet)?;
    let side = side_from_str(&req.side)
        .ok_or_else(|| AppError::BadRequest("side must be YES or NO".into()))?;
    let amount = parse_amount(&req.amount)?;
    let market_id = u64::try_from(req.market_id)
        .map_err(|_| AppError::BadRequest("market_id must be non-negative".into()))?;

    // Off-chain pre-check (fail fast / good UX). The on-chain ed25519 check is the
    // real guarantee — we rebuild the message ourselves and never trust the client's.
    let message = chain.bet_command_message(&user, market_id, side, amount, req.nonce, req.expiry);
    auth::verify_signature(&wallet, &req.signature, &message)?;
    let signature = auth::decode_signature(&req.signature)?;

    let ixs = chain.place_bet_ixs(&user, market_id, side, amount, req.nonce, req.expiry, &signature);
    let tx_sig = chain.submit(&ixs).await.map_err(AppError::Internal)?;

    repo::insert_bet(
        &state.db,
        &wallet,
        req.market_id,
        side_to_str(side),
        i64::try_from(amount).map_err(|_| AppError::BadRequest("amount too large".into()))?,
        i64::try_from(req.nonce).unwrap_or(i64::MAX),
        &req.signature,
        &tx_sig,
    )
    .await?;

    Ok(Json(SubmitResponse { tx_sig }))
}
