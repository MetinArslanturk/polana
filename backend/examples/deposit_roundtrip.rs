//! Debug helper: exercise the backend's deposit path end-to-end without a wallet —
//! build the unsigned tx (as `/deposits/prepare` does), sign it locally (as the
//! wallet would), then submit it (as `/deposits/submit` does).
//!
//!   RPC_URL=… PROGRAM_ID=… OPERATOR_KEYPAIR=… USER_KEYPAIR=… \
//!   SQLX_OFFLINE=true cargo run --example deposit_roundtrip

use anchor_client::{Signer, Transaction};
use base64::Engine as _;
use polana_backend::chain::ChainClient;
use polana_backend::config::ChainConfig;
use solana_keypair::{read_keypair_file, Keypair};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cfg = ChainConfig {
        rpc_url: std::env::var("RPC_URL")?,
        program_id: std::env::var("PROGRAM_ID")?,
        operator_keypair: std::env::var("OPERATOR_KEYPAIR")?,
        fee_bps: std::env::var("FEE_BPS").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
    };
    let chain = ChainClient::new(&cfg)?;
    let user: Keypair = read_keypair_file(std::env::var("USER_KEYPAIR")?)
        .map_err(|e| anyhow::anyhow!("read USER_KEYPAIR: {e}"))?;
    println!("user {}", user.pubkey());

    println!("== prepare (build_unsigned_deposit_tx)");
    let unsigned_b64 = chain.build_unsigned_deposit_tx(&user.pubkey(), 1_000_000_000).await?;

    println!("== sign locally (mimic wallet signTransaction)");
    let bytes = base64::engine::general_purpose::STANDARD.decode(&unsigned_b64)?;
    let mut tx: Transaction = bincode::deserialize(&bytes)?;
    let bh = tx.message.recent_blockhash;
    tx.try_sign(&[&user], bh)?;
    let signed_b64 = base64::engine::general_purpose::STANDARD.encode(bincode::serialize(&tx)?);

    println!("== submit (submit_signed_tx)");
    let sig = chain.submit_signed_tx(&signed_b64).await?;
    println!("deposit tx: {sig}");

    let bal = chain
        .get_user_balance(&user.pubkey())
        .await?
        .map(|b| b.balance)
        .unwrap_or(0);
    println!("✅ user balance: {bal} lamports");
    Ok(())
}
