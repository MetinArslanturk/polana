use anchor_lang::prelude::*;

use crate::command::{build_command_message, verify_ed25519_command, CommandAction};
use crate::constants::{BALANCE_SEED, CONFIG_SEED, INSTRUCTIONS_SYSVAR_ID, MARKET_SEED, POSITION_SEED};
use crate::error::PolanaError;
use crate::state::{Config, Market, MarketStatus, Position, Side, UserBalance};

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct PlaceBet<'info> {
    /// Operator submits the tx and pays rent/gas; the user authorizes via command.
    #[account(mut)]
    pub operator: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = config.operator == operator.key() @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    /// CHECK: the bettor; not a signer — authorized by the ed25519 command below.
    pub user: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [BALANCE_SEED, user.key().as_ref()],
        bump = user_balance.bump,
        constraint = user_balance.owner == user.key() @ PolanaError::Unauthorized,
    )]
    pub user_balance: Account<'info, UserBalance>,

    #[account(
        mut,
        seeds = [MARKET_SEED, &market_id.to_le_bytes()],
        bump = market.bump,
    )]
    pub market: Account<'info, Market>,

    #[account(
        init_if_needed,
        payer = operator,
        space = 8 + Position::INIT_SPACE,
        seeds = [POSITION_SEED, &market_id.to_le_bytes(), user.key().as_ref()],
        bump
    )]
    pub position: Account<'info, Position>,

    /// CHECK: Instructions sysvar, introspected to verify the ed25519 command.
    #[account(address = INSTRUCTIONS_SYSVAR_ID @ PolanaError::InvalidCommand)]
    pub instructions: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<PlaceBet>,
    market_id: u64,
    side: Side,
    amount: u64,
    nonce: u64,
    expiry: i64,
) -> Result<()> {
    require!(amount > 0, PolanaError::AmountZero);

    let now = Clock::get()?.unix_timestamp;
    require!(expiry > now, PolanaError::CommandExpired);

    let market = &mut ctx.accounts.market;
    require!(market.status == MarketStatus::Open, PolanaError::MarketNotOpen);
    require!(now < market.lock_ts, PolanaError::BettingClosed);

    let user_key = ctx.accounts.user.key();
    let user_balance = &mut ctx.accounts.user_balance;

    // Replay protection: command must carry the current nonce (CLAUDE.md §4).
    require!(user_balance.nonce == nonce, PolanaError::InvalidNonce);

    // Hardened: confirm the user signed exactly this command on-chain.
    let msg = build_command_message(
        CommandAction::Bet,
        &user_key,
        market_id,
        Some(side),
        amount,
        nonce,
        expiry,
    );
    verify_ed25519_command(&ctx.accounts.instructions.to_account_info(), &user_key, &msg)?;

    // Debit unstaked balance and consume the nonce.
    require!(
        user_balance.balance >= amount,
        PolanaError::InsufficientBalance
    );
    user_balance.balance -= amount;
    user_balance.nonce = user_balance
        .nonce
        .checked_add(1)
        .ok_or(PolanaError::Overflow)?;

    // Position bookkeeping.
    let position = &mut ctx.accounts.position;
    if position.owner == Pubkey::default() {
        position.owner = user_key;
        position.market_id = market_id;
        position.bump = ctx.bumps.position;
        market.total_bettors = market
            .total_bettors
            .checked_add(1)
            .ok_or(PolanaError::Overflow)?;
    }

    match side {
        Side::Yes => {
            position.yes_amount = position
                .yes_amount
                .checked_add(amount)
                .ok_or(PolanaError::Overflow)?;
            market.yes_pool = market.yes_pool.checked_add(amount).ok_or(PolanaError::Overflow)?;
        }
        Side::No => {
            position.no_amount = position
                .no_amount
                .checked_add(amount)
                .ok_or(PolanaError::Overflow)?;
            market.no_pool = market.no_pool.checked_add(amount).ok_or(PolanaError::Overflow)?;
        }
    }

    Ok(())
}
