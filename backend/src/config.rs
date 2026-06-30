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
    pub rpc_url: Option<String>,
    /// Deployed program id (Phase 3).
    pub program_id: Option<String>,
    /// Path to the operator keypair JSON (the on-chain authority).
    pub operator_keypair: Option<String>,
    /// Protocol fee in basis points applied at `initialize` (CLAUDE.md §3). 0 = off.
    pub fee_bps: u16,
}

/// Chain settings, present only when all three chain env vars are set.
pub struct ChainConfig {
    pub rpc_url: String,
    pub program_id: String,
    pub operator_keypair: String,
    /// Protocol fee in basis points used when the program is first initialized
    /// (CLAUDE.md §3). Defaults to 0; only takes effect at `initialize`.
    pub fee_bps: u16,
}

impl Config {
    /// The chain config if fully specified; `None` runs the API read-only (no operator).
    pub fn chain(&self) -> Option<ChainConfig> {
        match (&self.rpc_url, &self.program_id, &self.operator_keypair) {
            (Some(rpc_url), Some(program_id), Some(operator_keypair)) => Some(ChainConfig {
                rpc_url: rpc_url.clone(),
                program_id: program_id.clone(),
                operator_keypair: operator_keypair.clone(),
                fee_bps: self.fee_bps,
            }),
            _ => None,
        }
    }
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

        let fee_bps: u16 = std::env::var("FEE_BPS")
            .ok()
            .map(|v| v.parse())
            .transpose()
            .context("FEE_BPS must be a number of basis points (0–1000)")?
            .unwrap_or(0);

        Ok(Self {
            bind_addr,
            database_url,
            jwt_secret,
            admin_pubkeys,
            rpc_url: std::env::var("RPC_URL").ok(),
            program_id: std::env::var("PROGRAM_ID").ok(),
            operator_keypair: std::env::var("OPERATOR_KEYPAIR").ok(),
            fee_bps,
        })
    }
}
