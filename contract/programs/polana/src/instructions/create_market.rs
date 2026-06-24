use anchor_lang::prelude::*;

use crate::constants::{CONFIG_SEED, MARKET_SEED};
use crate::error::PolanaError;
use crate::state::{Config, Market, MarketStatus};

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct CreateMarket<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    #[account(
        init,
        payer = admin,
        space = 8 + Market::INIT_SPACE,
        seeds = [MARKET_SEED, &market_id.to_le_bytes()],
        bump
    )]
    pub market: Account<'info, Market>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<CreateMarket>, market_id: u64, lock_ts: i64) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    require!(lock_ts > now, PolanaError::LockTimeInPast);

    let market = &mut ctx.accounts.market;
    market.market_id = market_id;
    market.creator = ctx.accounts.admin.key();
    market.status = MarketStatus::Open;
    market.yes_pool = 0;
    market.no_pool = 0;
    market.winning_side = None;
    market.payout_remaining = 0;
    market.lock_ts = lock_ts;
    market.resolve_ts = 0;
    market.total_bettors = 0;
    market.bump = ctx.bumps.market;

    Ok(())
}
