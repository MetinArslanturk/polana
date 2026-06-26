//! Deposit flow (CLAUDE.md §4 step 2): deposit is **user-signed**. The backend
//! builds the unsigned tx, the wallet signs it, and the backend submits it to its
//! RPC (so the wallet needs no cluster/RPC knowledge).

use axum::{extract::State, routing::post, Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::AuthUser;
use crate::chain::parse_pubkey;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/deposits/prepare", post(prepare))
        .route("/deposits/submit", post(submit))
}

#[derive(Deserialize)]
struct PrepareRequest {
    amount: String,
}

#[derive(Serialize)]
struct PrepareResponse {
    /// base64 wire-format unsigned transaction for the wallet to sign.
    transaction: String,
}

async fn prepare(
    State(state): State<AppState>,
    AuthUser(wallet): AuthUser,
    Json(req): Json<PrepareRequest>,
) -> AppResult<Json<PrepareResponse>> {
    let chain = state.require_chain()?;
    let user = parse_pubkey(&wallet)?;
    let amount = req
        .amount
        .parse::<u64>()
        .map_err(|_| AppError::BadRequest("amount must be a u64 string (lamports)".into()))?;

    let transaction = chain
        .build_unsigned_deposit_tx(&user, amount)
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(PrepareResponse { transaction }))
}

#[derive(Deserialize)]
struct SubmitRequest {
    /// base64 wire-format transaction, signed by the user's wallet.
    transaction: String,
}

#[derive(Serialize)]
struct SubmitResponse {
    tx_sig: String,
}

async fn submit(
    State(state): State<AppState>,
    AuthUser(_wallet): AuthUser,
    Json(req): Json<SubmitRequest>,
) -> AppResult<Json<SubmitResponse>> {
    let chain = state.require_chain()?;
    let tx_sig = chain
        .submit_signed_tx(&req.transaction)
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(SubmitResponse { tx_sig }))
}
