use anchor_lang::prelude::*;

use crate::constants::{BPS_DENOMINATOR, CONFIG_SEED, MARKET_SEED};
use crate::error::PolanaError;
use crate::state::{Config, Market, MarketStatus, Side};

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct ResolveMarket<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    #[account(
        mut,
        seeds = [MARKET_SEED, &market_id.to_le_bytes()],
        bump = market.bump,
    )]
    pub market: Account<'info, Market>,
}

pub fn handler(ctx: Context<ResolveMarket>, _market_id: u64, winning_side: Side) -> Result<()> {
    // Must be locked first (Open → Locked → Resolved); can't resolve twice.
    require!(
        ctx.accounts.market.status == MarketStatus::Locked,
        PolanaError::MarketNotLocked
    );

    let total_pool = ctx
        .accounts
        .market
        .yes_pool
        .checked_add(ctx.accounts.market.no_pool)
        .ok_or(PolanaError::Overflow)?;

    // The winning pool decides whether this is a real settlement or a refund.
    let winning_pool = match winning_side {
        Side::Yes => ctx.accounts.market.yes_pool,
        Side::No => ctx.accounts.market.no_pool,
    };

    // Protocol fee is taken off the top of the *distributed* pool, but only on a
    // real market (a winning side with stake). On a refund (empty winning side,
    // CLAUDE.md §3) no fee is charged — everyone just gets their own stake back.
    // The fee must match exactly what `claim` deducts so the books balance.
    let fee: u64 = if winning_pool == 0 {
        0
    } else {
        let fee = (total_pool as u128)
            .checked_mul(ctx.accounts.config.fee_bps as u128)
            .ok_or(PolanaError::Overflow)?
            / BPS_DENOMINATOR;
        fee.try_into().map_err(|_| PolanaError::Overflow)?
    };

    // Distributable pool (what claimers can draw down); the fee stays in the vault
    // until `collect_fees`. Both still physically sit in the vault at this point.
    let distributable = total_pool.checked_sub(fee).ok_or(PolanaError::Overflow)?;

    let config = &mut ctx.accounts.config;
    config.fees_accrued = config
        .fees_accrued
        .checked_add(fee)
        .ok_or(PolanaError::Overflow)?;

    let market = &mut ctx.accounts.market;
    market.status = MarketStatus::Resolved;
    market.winning_side = Some(winning_side);
    // Owed to claimers (pool minus the protocol fee); drawn down per `claim`.
    market.payout_remaining = distributable;
    market.resolve_ts = Clock::get()?.unix_timestamp;

    Ok(())
}
