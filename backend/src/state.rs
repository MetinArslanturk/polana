//! Shared application state, injected into handlers via Axum's `State`.

use std::collections::HashSet;
use std::sync::Arc;

use sqlx::PgPool;

use crate::chain::ChainClient;
use crate::error::AppError;

#[derive(Clone)]
pub struct AppState {
    /// Postgres connection pool (cheap to clone — `Arc` inside).
    pub db: PgPool,
    /// HMAC secret for signing/verifying session JWTs.
    pub jwt_secret: Arc<String>,
    /// Wallets allowed to use admin endpoints.
    pub admin_pubkeys: Arc<HashSet<String>>,
    /// Solana operator; `None` runs the API read-only (no chain configured).
    pub chain: Option<Arc<ChainClient>>,
}

impl AppState {
    pub fn is_admin(&self, wallet: &str) -> bool {
        self.admin_pubkeys.contains(wallet)
    }

    /// The chain operator, or a 503 if the API is running read-only.
    pub fn require_chain(&self) -> Result<&ChainClient, AppError> {
        self.chain
            .as_deref()
            .ok_or_else(|| AppError::ServiceUnavailable("chain operator not configured".into()))
    }
}
