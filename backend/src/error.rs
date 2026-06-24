//! Central application error type and its HTTP representation.
//!
//! Handlers return `Result<T, AppError>`; `AppError` knows how to turn itself
//! into an Axum response with a JSON body. This keeps handlers thin (CLAUDE.md §6).

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// Errors surfaced from handlers/services.
///
/// Defined up front so handlers in later phases return a consistent JSON error
/// shape; not yet referenced while routes are trivial.
#[allow(dead_code)]
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Catch-all for unexpected failures (logged as 500, opaque to the client).
    #[error("internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::Internal(err) => {
                tracing::error!(error = %err, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal server error".to_string(),
                )
            }
        };

        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// Convenience alias for handler return types.
#[allow(dead_code)]
pub type AppResult<T> = Result<T, AppError>;
