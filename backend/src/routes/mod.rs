//! HTTP routing layer. Maps paths to handlers and applies shared middleware.
//! Business logic lives in repos/services; keep handlers thin (CLAUDE.md §6).

mod auth;
mod health;
mod markets;
mod me;

use axum::Router;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

/// Build the application router with all routes, middleware, and shared state.
pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(health::routes())
        .merge(auth::routes())
        .merge(markets::routes())
        .merge(me::routes())
        // Dev-friendly CORS so the Vite frontend (localhost:5173) can call the API.
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
