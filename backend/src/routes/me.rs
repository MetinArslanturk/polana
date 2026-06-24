//! Authenticated "who am I" endpoint — also exercises the `AuthUser` extractor.

use axum::{extract::State, routing::get, Json, Router};
use serde_json::{json, Value};

use crate::auth::AuthUser;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/me", get(me))
}

/// `GET /me` (auth required) — returns the caller's wallet and admin flag.
async fn me(State(state): State<AppState>, AuthUser(wallet): AuthUser) -> Json<Value> {
    let is_admin = state.is_admin(&wallet);
    Json(json!({ "wallet": wallet, "is_admin": is_admin }))
}
