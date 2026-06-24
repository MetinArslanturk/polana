//! Health/liveness endpoints.

use axum::{routing::get, Json, Router};
use serde_json::{json, Value};

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(root))
        .route("/health", get(health))
}

async fn root() -> &'static str {
    "polana-backend: ok. See /health"
}

async fn health() -> Json<Value> {
    Json(json!({ "service": "polana-backend", "status": "ok" }))
}
