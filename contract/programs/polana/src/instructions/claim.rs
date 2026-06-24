use anchor_lang::prelude::*;

use crate::constants::{BALANCE_SEED, BPS_DENOMINATOR, CONFIG_SEED, MARKET_SEED, POSITION_SEED};
use crate::error::PolanaError;
use crate::state::{Config, Market, MarketStatus, Position, Side, UserBalance};

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct Claim<'info> {
    /// Operator submits; the payout only ever credits the position owner, so no
    /// user command is required here (CLAUDE.md §4/§5). `mut` so the closed
    /// Position's rent is refunded back to the operator that paid it at bet time.
    #[account(mut)]
    pub operator: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = config.operator == operator.key() @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    /// CHECK: the position owner whose balance gets credited.
    pub user: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [MARKET_SEED, &market_id.to_le_bytes()],
        bump = market.bump,
    )]
    pub market: Account<'info, Market>,

    // Settled exactly once, then closed (rent → operator). A second claim finds
    // no account, so double-claim is impossible without a `claimed` flag.
    #[account(
        mut,
        seeds = [POSITION_SEED, &market_id.to_le_bytes(), user.key().as_ref()],
        bump = position.bump,
        constraint = position.owner == user.key() @ PolanaError::Unauthorized,
        close = operator,
    )]
    pub position: Account<'info, Position>,

    #[account(
        mut,
        seeds = [BALANCE_SEED, user.key().as_ref()],
        bump = user_balance.bump,
        constraint = user_balance.owner == user.key() @ PolanaError::Unauthorized,
    )]
    pub user_balance: Account<'info, UserBalance>,
}

pub fn handler(ctx: Context<Claim>, _market_id: u64) -> Result<()> {
    let market = &ctx.accounts.market;
    require!(
        market.status == MarketStatus::Resolved,
        PolanaError::NotResolved
    );
    let winning_side = market.winning_side.ok_or(PolanaError::NotResolved)?;

    let position = &ctx.accounts.position;
    let total_pool = (market.yes_pool as u128)
        .checked_add(market.no_pool as u128)
        .ok_or(PolanaError::Overflow)?;
    let winning_pool = match winning_side {
        Side::Yes => market.yes_pool,
        Side::No => market.no_pool,
    } as u128;

    // Parimutuel payout (integer math, round down per user; dust stays in vault).
    let payout: u128 = if winning_pool == 0 {
        // No stake on the winning side → refund everyone their own total stake
        // (covers the one-sided-market and no-winners edge cases, CLAUDE.md §3).
        (position.yes_amount as u128)
            .checked_add(position.no_amount as u128)
            .ok_or(PolanaError::Overflow)?
    } else {
        let user_stake = match winning_side {
            Side::Yes => position.yes_amount,
            Side::No => position.no_amount,
        } as u128;

        if user_stake == 0 {
            0 // bet only on the losing side
        } else {
            // Optional protocol fee taken off the top (fee_bps = 0 in v1).
            let fee = total_pool
                .checked_mul(ctx.accounts.config.fee_bps as u128)
                .ok_or(PolanaError::Overflow)?
                / BPS_DENOMINATOR;
            let distributable = total_pool.checked_sub(fee).ok_or(PolanaError::Overflow)?;
            // payout = distributable * stake / winning_pool
            distributable
                .checked_mul(user_stake)
                .ok_or(PolanaError::Overflow)?
                / winning_pool
        }
    };

    let payout: u64 = payout.try_into().map_err(|_| PolanaError::Overflow)?;
    // Losers (zero payout) have nothing to settle; reject so claim is always
    // meaningful and the Position is only closed when value actually moves.
    require!(payout > 0, PolanaError::NothingToClaim);

    // Draw down the market's outstanding liability, then credit the winner.
    let market = &mut ctx.accounts.market;
    market.payout_remaining = market
        .payout_remaining
        .checked_sub(payout)
        .ok_or(PolanaError::Overflow)?;

    let user_balance = &mut ctx.accounts.user_balance;
    user_balance.balance = user_balance
        .balance
        .checked_add(payout)
        .ok_or(PolanaError::Overflow)?;

    // The `close = operator` constraint closes the Position on success.
    Ok(())
}
