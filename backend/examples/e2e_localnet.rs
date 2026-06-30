//! End-to-end Phase 3 flow against a local validator with the program deployed.
//!
//! Drives every instruction the backend uses, via the backend's own chain layer:
//!   initialize → create_market → deposit (user-signed) → place_bet (signed
//!   command, operator-submitted) → lock → resolve → claim → withdraw.
//!
//! Run:
//!   RPC_URL=http://127.0.0.1:8899 \
//!   PROGRAM_ID=<id> OPERATOR_KEYPAIR=<path> \
//!   cargo run --example e2e_localnet
//!
//! Requires SQLX_OFFLINE=true at build time (it links the lib, which has the
//! compile-time-checked queries) but never touches Postgres at runtime.

use anchor_client::Signer;
use polana::state::Side;
use polana_backend::chain::ChainClient;
use polana_backend::config::ChainConfig;
use solana_keypair::Keypair;

const SOL: u64 = 1_000_000_000;

fn sign_command(user: &Keypair, message: &[u8]) -> [u8; 64] {
    user.sign_message(message)
        .as_ref()
        .try_into()
        .expect("64-byte signature")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cfg = ChainConfig {
        rpc_url: std::env::var("RPC_URL")?,
        program_id: std::env::var("PROGRAM_ID")?,
        operator_keypair: std::env::var("OPERATOR_KEYPAIR")?,
        fee_bps: std::env::var("FEE_BPS").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
    };
    let chain = ChainClient::new(&cfg)?;
    println!("operator {} / program {}", chain.operator_pubkey(), chain.program_id());

    chain.health_check().await?;
    chain.ensure_initialized().await?;

    // The protocol fee is whatever the program was initialized with (FEE_BPS).
    // Everything below is computed from it so the e2e is correct at any setting.
    let fee_bps = chain.get_config().await?.expect("config initialized").fee_bps;
    println!("fee_bps = {fee_bps}");

    let now = chrono::Utc::now().timestamp();
    let lock_ts = now + 3600;
    let expiry = now + 120;
    // Unique market id per run so reruns don't collide.
    let market_id: u64 = (now as u64) % 1_000_000_000;
    println!("== create_market {market_id}");
    chain.submit(&[chain.create_market_ix(market_id, lock_ts)]).await?;

    // Two bettors: alice YES 2 SOL, bob NO 1 SOL.
    let alice = Keypair::new();
    let bob = Keypair::new();
    for (name, kp) in [("alice", &alice), ("bob", &bob)] {
        chain.airdrop(&kp.pubkey(), 5 * SOL).await?;
        println!("airdropped {name} {}", kp.pubkey());
    }

    println!("== deposits (user-signed)");
    chain
        .send_user_signed(&[chain.deposit_ix(&alice.pubkey(), 2 * SOL)], &alice)
        .await?;
    chain
        .send_user_signed(&[chain.deposit_ix(&bob.pubkey(), SOL)], &bob)
        .await?;
    assert_eq!(chain.get_user_balance(&alice.pubkey()).await?.unwrap().balance, 2 * SOL);

    println!("== place_bet (signed command, operator-submitted)");
    for (kp, side, amount) in [(&alice, Side::Yes, 2 * SOL), (&bob, Side::No, SOL)] {
        let nonce = chain.get_user_nonce(&kp.pubkey()).await?;
        let msg = chain.bet_command_message(&kp.pubkey(), market_id, side, amount, nonce, expiry);
        let sig = sign_command(kp, &msg);
        chain
            .submit(&chain.place_bet_ixs(&kp.pubkey(), market_id, side, amount, nonce, expiry, &sig))
            .await?;
    }
    let market = chain.get_market(market_id).await?.unwrap();
    assert_eq!(market.yes_pool, 2 * SOL);
    assert_eq!(market.no_pool, SOL);
    assert_eq!(chain.get_user_balance(&alice.pubkey()).await?.unwrap().balance, 0);
    println!("   pools: yes={} no={}", market.yes_pool, market.no_pool);

    println!("== lock + resolve YES");
    chain.submit(&[chain.lock_market_ix(market_id)]).await?;
    chain.submit(&[chain.resolve_market_ix(market_id, Side::Yes)]).await?;

    println!("== claim (operator on behalf of winner)");
    // Parimutuel: the 3 SOL pool minus the protocol fee goes to the sole winner.
    let pool = 3 * SOL;
    let fee = (pool as u128 * fee_bps as u128 / 10_000) as u64;
    let expected_payout = pool - fee;
    chain.submit(&[chain.claim_ix(&alice.pubkey(), market_id)]).await?;
    let alice_bal = chain.get_user_balance(&alice.pubkey()).await?.unwrap().balance;
    assert_eq!(alice_bal, expected_payout, "winner takes the pool minus the fee");
    assert!(
        chain.get_position(market_id, &alice.pubkey()).await?.is_none(),
        "position closed on claim"
    );
    // Bob (loser) cannot claim.
    assert!(
        chain.submit(&[chain.claim_ix(&bob.pubkey(), market_id)]).await.is_err(),
        "loser claim should fail (NothingToClaim)"
    );

    // The fee accrued at resolve; sweep it to the operator treasury (when set).
    let accrued = chain.get_config().await?.unwrap().fees_accrued;
    assert_eq!(accrued, fee, "fee accrued at resolve");
    if fee > 0 {
        println!("== collect_fees ({fee} lamports)");
        chain.submit(&[chain.collect_fees_ix(&chain.operator_pubkey(), fee)]).await?;
        assert_eq!(chain.get_config().await?.unwrap().fees_accrued, 0, "fees swept");
    }

    println!("== withdraw (signed command)");
    let nonce = chain.get_user_nonce(&alice.pubkey()).await?;
    let amount = expected_payout;
    let msg = chain.withdraw_command_message(&alice.pubkey(), amount, nonce, expiry);
    let sig = sign_command(&alice, &msg);
    chain
        .submit(&chain.withdraw_ixs(&alice.pubkey(), amount, nonce, expiry, &sig))
        .await?;
    assert_eq!(chain.get_user_balance(&alice.pubkey()).await?.unwrap().balance, 0);

    // --- Edge case: one-sided market → the empty side "wins" → everyone refunded (§3) ---
    println!("== refund scenario (one-sided market, empty winning side)");
    let carol = Keypair::new();
    chain.airdrop(&carol.pubkey(), 5 * SOL).await?;
    let refund_market = market_id + 1;
    chain.submit(&[chain.create_market_ix(refund_market, lock_ts)]).await?;
    chain
        .send_user_signed(&[chain.deposit_ix(&carol.pubkey(), 2 * SOL)], &carol)
        .await?;
    {
        let nonce = chain.get_user_nonce(&carol.pubkey()).await?;
        let msg = chain.bet_command_message(&carol.pubkey(), refund_market, Side::Yes, 2 * SOL, nonce, expiry);
        let sig = sign_command(&carol, &msg);
        chain
            .submit(&chain.place_bet_ixs(&carol.pubkey(), refund_market, Side::Yes, 2 * SOL, nonce, expiry, &sig))
            .await?;
    }
    chain.submit(&[chain.lock_market_ix(refund_market)]).await?;
    // Resolve NO, but nobody bet NO → winning pool is empty → refund all stakes.
    chain.submit(&[chain.resolve_market_ix(refund_market, Side::No)]).await?;
    chain.submit(&[chain.claim_ix(&carol.pubkey(), refund_market)]).await?;
    assert_eq!(
        chain.get_user_balance(&carol.pubkey()).await?.unwrap().balance,
        2 * SOL,
        "carol refunded her own stake when the winning side was empty"
    );
    println!("   carol refunded 2 SOL ✓");

    println!("\n✅ e2e OK: settlement (deposit→bet→resolve→claim→withdraw) + refund edge case confirmed on localnet");
    Ok(())
}
