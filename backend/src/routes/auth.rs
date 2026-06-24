//! SIWS auth endpoints: request a nonce, then verify a signed message for a JWT.

use axum::{extract::State, routing::post, Json, Router};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::{self, NONCE_TTL_SECS};
use crate::error::{AppError, AppResult};
use crate::repo;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/nonce", post(nonce))
        .route("/auth/verify", post(verify))
}

#[derive(Deserialize)]
struct NonceRequest {
    wallet: String,
}

#[derive(Serialize)]
struct NonceResponse {
    /// The exact message the client must sign.
    message: String,
}

/// `POST /auth/nonce` — issue a single-use challenge for `wallet`.
async fn nonce(
    State(state): State<AppState>,
    Json(req): Json<NonceRequest>,
) -> AppResult<Json<NonceResponse>> {
    // Reject malformed wallets early.
    auth::decode_pubkey(&req.wallet)?;

    let nonce = uuid::Uuid::new_v4().to_string();
    let expires_at = Utc::now() + Duration::seconds(NONCE_TTL_SECS);
    repo::upsert_login_nonce(&state.db, &req.wallet, &nonce, expires_at).await?;

    Ok(Json(NonceResponse {
        message: auth::login_message(&req.wallet, &nonce),
    }))
}

#[derive(Deserialize)]
struct VerifyRequest {
    wallet: String,
    /// base58 ed25519 signature over the message from `/auth/nonce`.
    signature: String,
}

#[derive(Serialize)]
struct VerifyResponse {
    token: String,
}

/// `POST /auth/verify` — check the signed nonce and issue a session JWT.
async fn verify(
    State(state): State<AppState>,
    Json(req): Json<VerifyRequest>,
) -> AppResult<Json<VerifyResponse>> {
    let (nonce, expires_at) = repo::take_login_nonce(&state.db, &req.wallet)
        .await?
        .ok_or_else(|| AppError::BadRequest("no pending nonce; request one first".into()))?;

    if Utc::now() > expires_at {
        return Err(AppError::BadRequest("nonce has expired; request a new one".into()));
    }

    let message = auth::login_message(&req.wallet, &nonce);
    auth::verify_siws(&req.wallet, &req.signature, &message)?;

    repo::upsert_user(&state.db, &req.wallet).await?;
    let token = auth::issue_jwt(&state.jwt_secret, &req.wallet)?;

    Ok(Json(VerifyResponse { token }))
}
