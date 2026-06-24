//! Read-only market endpoints, served from the Postgres cache.

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};

use crate::error::{AppError, AppResult};
use crate::models::MarketDto;
use crate::repo;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/markets", get(list))
        .route("/markets/:id", get(detail))
}

/// `GET /markets` — all markets, newest first.
async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<MarketDto>>> {
    let markets = repo::list_markets(&state.db).await?;
    Ok(Json(markets.into_iter().map(MarketDto::from).collect()))
}

/// `GET /markets/:id` — one market, or 404.
async fn detail(
    State(state): State<AppState>,
    Path(market_id): Path<i64>,
) -> AppResult<Json<MarketDto>> {
    let market = repo::get_market(&state.db, market_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("market {market_id} not found")))?;
    Ok(Json(MarketDto::from(market)))
}
