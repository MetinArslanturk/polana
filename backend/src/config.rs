//! Application configuration, loaded from the environment (see `.env.example`).

use std::net::SocketAddr;

use anyhow::Context;

/// Strongly-typed view of the process environment.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address the HTTP server binds to (`HOST` + `PORT`).
    pub bind_addr: SocketAddr,
    /// Postgres connection string.
    pub database_url: String,
    /// JWT signing secret for sessions.
    pub jwt_secret: String,
    /// Wallet pubkeys (base58) allowed to use admin endpoints.
    pub admin_pubkeys: Vec<String>,

    /// Solana RPC endpoint (Phase 3).
    #[allow(dead_code)]
    pub rpc_url: Option<String>,
    /// Deployed program id (Phase 3).
    #[allow(dead_code)]
    pub program_id: Option<String>,
}

impl Config {
    /// Load configuration from the process environment (reads `.env` first).
    pub fn from_env() -> anyhow::Result<Self> {
        let _ = dotenvy::dotenv();

        let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port: u16 = std::env::var("PORT")
            .ok()
            .map(|p| p.parse())
            .transpose()
            .context("PORT must be a valid port number")?
            .unwrap_or(8080);
        let bind_addr: SocketAddr = format!("{host}:{port}")
            .parse()
            .context("invalid HOST/PORT")?;

        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
        let jwt_secret = std::env::var("JWT_SECRET").context("JWT_SECRET must be set")?;

        let admin_pubkeys = std::env::var("ADMIN_PUBKEYS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Ok(Self {
            bind_addr,
            database_url,
            jwt_secret,
            admin_pubkeys,
            rpc_url: std::env::var("RPC_URL").ok(),
            program_id: std::env::var("PROGRAM_ID").ok(),
        })
    }
}
