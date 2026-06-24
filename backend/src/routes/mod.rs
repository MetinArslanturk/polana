//! HTTP routing layer. Assembles the Axum `Router` from per-feature modules.
//!
//! Keep this layer thin: it maps paths to handlers and applies middleware.
//! Business logic lives in `services`, data access in `repositories` (CLAUDE.md §6).

mod health;

use axum::Router;
use tower_http::trace::TraceLayer;

/// Build the application router with all routes and shared middleware.
pub fn app() -> Router {
    Router::new()
        .merge(health::routes())
        .layer(TraceLayer::new_for_http())
}
