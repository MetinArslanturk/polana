//! Application configuration, loaded from the environment (see `.env.example`).
//!
//! Phase 0 only needs the HTTP bind address. The chain / database / auth fields
//! are declared as `Option` so the loader stays green before those phases land;
//! they are promoted to required as each phase wires them in.

use std::net::SocketAddr;

/// Strongly-typed view of the process environment.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address the HTTP server binds to (`HOST` + `PORT`).
    pub bind_addr: SocketAddr,

    // --- Reserved for later phases (see CLAUDE.md §6). Optional until wired. ---
    /// Postgres connection string (Phase 2).
    #[allow(dead_code)]
    pub database_url: Option<String>,
    /// Solana RPC endpoint (Phase 3).
    #[allow(dead_code)]
    pub rpc_url: Option<String>,
    /// Deployed program id (Phase 3).
    #[allow(dead_code)]
    pub program_id: Option<String>,
    /// JWT signing secret for sessions (Phase 2).
    #[allow(dead_code)]
    pub jwt_secret: Option<String>,
}

impl Config {
    /// Load configuration from the process environment.
    ///
    /// Reads `.env` first (via `dotenvy`) so local dev mirrors prod env vars.
    /// Only `HOST`/`PORT` have defaults; everything else is optional for now.
    pub fn from_env() -> anyhow::Result<Self> {
        // Best-effort: a missing .env file is fine (env vars may come from the shell).
        let _ = dotenvy::dotenv();

        let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port: u16 = std::env::var("PORT")
            .ok()
            .map(|p| p.parse())
            .transpose()?
            .unwrap_or(8080);

        let bind_addr: SocketAddr = format!("{host}:{port}").parse()?;

        Ok(Self {
            bind_addr,
            database_url: std::env::var("DATABASE_URL").ok(),
            rpc_url: std::env::var("RPC_URL").ok(),
            program_id: std::env::var("PROGRAM_ID").ok(),
            jwt_secret: std::env::var("JWT_SECRET").ok(),
        })
    }
}
