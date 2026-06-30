use anchor_lang::prelude::*;
use anchor_lang::system_program::{transfer, Transfer};

use crate::constants::{CONFIG_SEED, VAULT_SEED};
use crate::error::PolanaError;
use crate::state::Config;

/// Admin sweeps accrued protocol fees out of the vault to a recipient.
///
/// Fees are accrued at `resolve_market` (taken off the top of the distributed
/// pool) and tracked in `Config.fees_accrued`. They physically sit in the vault
/// until collected. This draws `amount` down from `fees_accrued` and signs the
/// vault → recipient transfer with the vault PDA — the same mechanism as
/// `withdraw`, but authorized by the admin rather than a user command, and
/// bounded by the accrued total so it can never touch user/market funds.
#[derive(Accounts)]
pub struct CollectFees<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ PolanaError::Unauthorized,
    )]
    pub config: Account<'info, Config>,

    #[account(mut, seeds = [VAULT_SEED], bump = config.vault_bump)]
    pub vault: SystemAccount<'info>,

    /// CHECK: fee recipient (treasury); the admin chooses where fees go.
    #[account(mut)]
    pub recipient: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<CollectFees>, amount: u64) -> Result<()> {
    require!(amount > 0, PolanaError::AmountZero);

    let vault_bump = ctx.accounts.config.vault_bump;

    let config = &mut ctx.accounts.config;
    // Never sweep more than has been accrued — the rest of the vault belongs to
    // users and unresolved/unclaimed markets (the vault invariant, CLAUDE.md §3).
    require!(
        config.fees_accrued >= amount,
        PolanaError::InsufficientFees
    );
    config.fees_accrued -= amount;

    // vault → recipient, signed by the vault PDA.
    let vault_seeds: &[&[u8]] = &[VAULT_SEED, std::slice::from_ref(&vault_bump)];
    let signer_seeds: &[&[&[u8]]] = &[vault_seeds];
    transfer(
        CpiContext::new_with_signer(
            ctx.accounts.system_program.key(),
            Transfer {
                from: ctx.accounts.vault.to_account_info(),
                to: ctx.accounts.recipient.to_account_info(),
            },
            signer_seeds,
        ),
        amount,
    )?;

    Ok(())
}
