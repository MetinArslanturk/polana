use anchor_lang::prelude::*;

use crate::constants::{CONFIG_SEED, MARKET_SEED};
use crate::error::PolanaError;
use crate::state::{Config, Market, MarketStatus};

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct LockMarket<'info> {
    pub authority: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = (config.admin == authority.key() || config.operator == authority.key())
            @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    #[account(
        mut,
        seeds = [MARKET_SEED, &market_id.to_le_bytes()],
        bump = market.bump,
    )]
    pub market: Account<'info, Market>,
}

pub fn handler(ctx: Context<LockMarket>, _market_id: u64) -> Result<()> {
    let market = &mut ctx.accounts.market;
    require!(market.status == MarketStatus::Open, PolanaError::MarketNotOpen);
    market.status = MarketStatus::Locked;
    Ok(())
}
