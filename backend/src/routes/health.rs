//! Health/liveness endpoints. Used by humans and (later) orchestration probes.

use axum::{routing::get, Json, Router};
use serde_json::{json, Value};

pub fn routes() -> Router {
    Router::new()
        .route("/", get(root))
        .route("/health", get(health))
}

/// Friendly root response so hitting the bare host isn't a 404.
async fn root() -> &'static str {
    "polana-backend: ok. See /health"
}

/// Liveness probe. Returns the service name and a static status.
async fn health() -> Json<Value> {
    Json(json!({
        "service": "polana-backend",
        "status": "ok",
    }))
}
