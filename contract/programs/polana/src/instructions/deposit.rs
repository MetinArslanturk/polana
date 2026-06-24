use anchor_lang::prelude::*;
use anchor_lang::system_program::{transfer, Transfer};

use crate::constants::{BALANCE_SEED, VAULT_SEED};
use crate::error::PolanaError;
use crate::state::UserBalance;

#[derive(Accounts)]
pub struct Deposit<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        init_if_needed,
        payer = user,
        space = 8 + UserBalance::INIT_SPACE,
        seeds = [BALANCE_SEED, user.key().as_ref()],
        bump
    )]
    pub user_balance: Account<'info, UserBalance>,

    /// System-owned PDA that custodies all deposited lamports.
    #[account(mut, seeds = [VAULT_SEED], bump)]
    pub vault: SystemAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<Deposit>, amount: u64) -> Result<()> {
    require!(amount > 0, PolanaError::AmountZero);

    // Real on-chain transfer: user → vault (the user is the signer here, §4 step 2).
    transfer(
        CpiContext::new(
            ctx.accounts.system_program.key(),
            Transfer {
                from: ctx.accounts.user.to_account_info(),
                to: ctx.accounts.vault.to_account_info(),
            },
        ),
        amount,
    )?;

    let user_balance = &mut ctx.accounts.user_balance;
    // First-time init: stamp owner/bump (init_if_needed zero-fills the rest).
    if user_balance.owner == Pubkey::default() {
        user_balance.owner = ctx.accounts.user.key();
        user_balance.bump = ctx.bumps.user_balance;
    }
    require_keys_eq!(
        user_balance.owner,
        ctx.accounts.user.key(),
        PolanaError::Unauthorized
    );

    user_balance.balance = user_balance
        .balance
        .checked_add(amount)
        .ok_or(PolanaError::Overflow)?;

    Ok(())
}
