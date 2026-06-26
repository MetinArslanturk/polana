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
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/me", get(me))
        .route("/me/claim/:market_id", post(claim))
}

/// `GET /me` (auth) — the caller's wallet and admin flag.
async fn me(State(state): State<AppState>, AuthUser(wallet): AuthUser) -> Json<Value> {
    let is_admin = state.is_admin(&wallet);
    Json(json!({ "wallet": wallet, "is_admin": is_admin }))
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
