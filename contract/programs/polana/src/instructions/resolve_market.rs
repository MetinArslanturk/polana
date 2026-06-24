use anchor_lang::prelude::*;

use crate::constants::{CONFIG_SEED, MARKET_SEED};
use crate::error::PolanaError;
use crate::state::{Config, Market, MarketStatus, Side};

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct ResolveMarket<'info> {
    pub admin: Signer<'info>,

    #[account(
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
    let market = &mut ctx.accounts.market;
    // Must be locked first (Open → Locked → Resolved); can't resolve twice.
    require!(
        market.status == MarketStatus::Locked,
        PolanaError::MarketNotLocked
    );

    market.status = MarketStatus::Resolved;
    market.winning_side = Some(winning_side);
    // The full pool is now owed to claimers; drawn down as each `claim` settles.
    market.payout_remaining = market
        .yes_pool
        .checked_add(market.no_pool)
        .ok_or(PolanaError::Overflow)?;
    market.resolve_ts = Clock::get()?.unix_timestamp;

    Ok(())
}
