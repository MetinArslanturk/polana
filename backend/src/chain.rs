//! Solana operator: owns the operator keypair and an RPC client, and (in later
//! steps) builds/simulates/sends the program's instructions on users' behalf.
//!
//! Version alignment is via `anchor-client`/`anchor-lang` 1.0, the same as the
//! on-chain `polana` program crate we depend on for instruction types.

use std::str::FromStr;

use anchor_client::{CommitmentConfig, Signer};
use anchor_lang::prelude::Pubkey;
use anyhow::Context;
use solana_keypair::{read_keypair_file, Keypair};
use solana_rpc_client::nonblocking::rpc_client::RpcClient;

use crate::config::ChainConfig;

/// The backend's Solana operator.
pub struct ChainClient {
    rpc: RpcClient,
    operator: Keypair,
    program_id: Pubkey,
}

impl ChainClient {
    /// Build from chain config: load the operator keypair, parse the program id,
    /// and open an RPC client (confirmed commitment).
    pub fn new(cfg: &ChainConfig) -> anyhow::Result<Self> {
        let operator = read_keypair_file(&cfg.operator_keypair)
            .map_err(|e| anyhow::anyhow!("failed to read OPERATOR_KEYPAIR: {e}"))?;
        let program_id = Pubkey::from_str(&cfg.program_id).context("invalid PROGRAM_ID")?;
        let rpc = RpcClient::new_with_commitment(cfg.rpc_url.clone(), CommitmentConfig::confirmed());

        Ok(Self {
            rpc,
            operator,
            program_id,
        })
    }

    // Used by the instruction builders added in the next step.
    #[allow(dead_code)]
    pub fn operator_pubkey(&self) -> Pubkey {
        self.operator.pubkey()
    }

    #[allow(dead_code)]
    pub fn program_id(&self) -> Pubkey {
        self.program_id
    }

    /// Connectivity check used at startup — confirms the RPC is reachable.
    pub async fn health_check(&self) -> anyhow::Result<()> {
        let version = self.rpc.get_version().await.context("RPC get_version failed")?;
        tracing::info!(
            operator = %self.operator.pubkey(),
            program_id = %self.program_id,
            solana_core = %version.solana_core,
            "chain client connected"
        );
        Ok(())
    }
}
