use anchor_lang::prelude::*;
use anchor_lang::system_program::{transfer, Transfer};

use crate::command::{build_command_message, verify_ed25519_command, CommandAction};
use crate::constants::{BALANCE_SEED, CONFIG_SEED, INSTRUCTIONS_SYSVAR_ID, VAULT_SEED};
use crate::error::PolanaError;
use crate::state::{Config, UserBalance};

#[derive(Accounts)]
pub struct Withdraw<'info> {
    /// Operator submits the tx; the user authorizes via the ed25519 command.
    pub operator: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = config.operator == operator.key() @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    /// CHECK: recipient; not a signer — authorized by the ed25519 command.
    #[account(mut)]
    pub user: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [BALANCE_SEED, user.key().as_ref()],
        bump = user_balance.bump,
        constraint = user_balance.owner == user.key() @ PolanaError::Unauthorized,
    )]
    pub user_balance: Account<'info, UserBalance>,

    #[account(mut, seeds = [VAULT_SEED], bump = config.vault_bump)]
    pub vault: SystemAccount<'info>,

    /// CHECK: Instructions sysvar, introspected to verify the ed25519 command.
    #[account(address = INSTRUCTIONS_SYSVAR_ID @ PolanaError::InvalidCommand)]
    pub instructions: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<Withdraw>, amount: u64, nonce: u64, expiry: i64) -> Result<()> {
    require!(amount > 0, PolanaError::AmountZero);

    let now = Clock::get()?.unix_timestamp;
    require!(expiry > now, PolanaError::CommandExpired);

    let user_key = ctx.accounts.user.key();
    let vault_bump = ctx.accounts.config.vault_bump;

    {
        let user_balance = &mut ctx.accounts.user_balance;
        require!(user_balance.nonce == nonce, PolanaError::InvalidNonce);

        // Hardened: confirm the user signed exactly this withdraw command.
        let msg = build_command_message(
            CommandAction::Withdraw,
            &user_key,
            0,
            None,
            amount,
            nonce,
            expiry,
        );
        verify_ed25519_command(&ctx.accounts.instructions.to_account_info(), &user_key, &msg)?;

        require!(
            user_balance.balance >= amount,
            PolanaError::InsufficientBalance
        );
        user_balance.balance -= amount;
        user_balance.nonce = user_balance
            .nonce
            .checked_add(1)
            .ok_or(PolanaError::Overflow)?;
    }

    // Real on-chain transfer: vault → user, signed by the vault PDA.
    let vault_seeds: &[&[u8]] = &[VAULT_SEED, std::slice::from_ref(&vault_bump)];
    let signer_seeds: &[&[&[u8]]] = &[vault_seeds];
    transfer(
        CpiContext::new_with_signer(
            ctx.accounts.system_program.key(),
            Transfer {
                from: ctx.accounts.vault.to_account_info(),
                to: ctx.accounts.user.to_account_info(),
            },
            signer_seeds,
        ),
        amount,
    )?;

    Ok(())
}
