pub mod command;
pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use instructions::*;
pub use state::*;

declare_id!("6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp");

#[program]
pub mod polana {
    use super::*;

    /// One-time setup: create `Config` and record operator/admin/fee.
    pub fn initialize(
        ctx: Context<Initialize>,
        operator: Pubkey,
        admin: Pubkey,
        fee_bps: u16,
    ) -> Result<()> {
        instructions::initialize::handler(ctx, operator, admin, fee_bps)
    }

    /// Admin creates a new binary market (Open).
    pub fn create_market(ctx: Context<CreateMarket>, market_id: u64, lock_ts: i64) -> Result<()> {
        instructions::create_market::handler(ctx, market_id, lock_ts)
    }

    /// User deposits lamports into the vault; credits their unstaked balance.
    pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
        instructions::deposit::handler(ctx, amount)
    }

    /// Operator places a bet on behalf of a user (ed25519 command verified).
    pub fn place_bet(
        ctx: Context<PlaceBet>,
        market_id: u64,
        side: Side,
        amount: u64,
        nonce: u64,
        expiry: i64,
    ) -> Result<()> {
        instructions::place_bet::handler(ctx, market_id, side, amount, nonce, expiry)
    }

    /// Admin/operator stops a market from accepting bets (Open → Locked).
    pub fn lock_market(ctx: Context<LockMarket>, market_id: u64) -> Result<()> {
        instructions::lock_market::handler(ctx, market_id)
    }

    /// Admin sets the winning side (Locked → Resolved).
    pub fn resolve_market(
        ctx: Context<ResolveMarket>,
        market_id: u64,
        winning_side: Side,
    ) -> Result<()> {
        instructions::resolve_market::handler(ctx, market_id, winning_side)
    }

    /// Credit a winner's parimutuel payout (or refund) to their balance.
    pub fn claim(ctx: Context<Claim>, market_id: u64) -> Result<()> {
        instructions::claim::handler(ctx, market_id)
    }

    /// Operator releases vault funds to the user (ed25519 command verified).
    pub fn withdraw(ctx: Context<Withdraw>, amount: u64, nonce: u64, expiry: i64) -> Result<()> {
        instructions::withdraw::handler(ctx, amount, nonce, expiry)
    }

    /// Admin sweeps accrued protocol fees from the vault to a recipient.
    pub fn collect_fees(ctx: Context<CollectFees>, amount: u64) -> Result<()> {
        instructions::collect_fees::handler(ctx, amount)
    }
}
