//! Withdraw command flow — same shape as bets: prepare a signed command, then
//! submit `[ed25519_verify, withdraw]` (operator-signed) to release vault funds.

use axum::{extract::State, routing::post, Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::{self, AuthUser, COMMAND_TTL_SECS};
use crate::chain::parse_pubkey;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/withdrawals/prepare", post(prepare))
        .route("/withdrawals", post(submit))
}

fn parse_amount(s: &str) -> AppResult<u64> {
    s.parse::<u64>()
        .map_err(|_| AppError::BadRequest("amount must be a u64 string (lamports)".into()))
}

#[derive(Deserialize)]
struct PrepareRequest {
    amount: String,
}

#[derive(Serialize)]
struct PrepareResponse {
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
    let amount = parse_amount(&req.amount)?;

    let nonce = chain.get_user_nonce(&user).await.map_err(AppError::Internal)?;
    let expiry = chrono::Utc::now().timestamp() + COMMAND_TTL_SECS;
    let message = chain.withdraw_command_message(&user, amount, nonce, expiry);

    Ok(Json(PrepareResponse {
        message: bs58::encode(message).into_string(),
        nonce,
        expiry,
    }))
}

#[derive(Deserialize)]
struct SubmitRequest {
    amount: String,
    nonce: u64,
    expiry: i64,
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
    let amount = parse_amount(&req.amount)?;

    let message = chain.withdraw_command_message(&user, amount, req.nonce, req.expiry);
    auth::verify_signature(&wallet, &req.signature, &message)?;
    let signature = auth::decode_signature(&req.signature)?;

    let ixs = chain.withdraw_ixs(&user, amount, req.nonce, req.expiry, &signature);
    let tx_sig = chain.submit(&ixs).await.map_err(AppError::Internal)?;

    Ok(Json(SubmitResponse { tx_sig }))
}
