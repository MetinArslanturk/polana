use anchor_lang::prelude::*;

use crate::constants::{CONFIG_SEED, MAX_FEE_BPS, VAULT_SEED};
use crate::error::PolanaError;
use crate::state::Config;

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    #[account(
        init,
        payer = payer,
        space = 8 + Config::INIT_SPACE,
        seeds = [CONFIG_SEED],
        bump
    )]
    pub config: Account<'info, Config>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<Initialize>,
    operator: Pubkey,
    admin: Pubkey,
    fee_bps: u16,
) -> Result<()> {
    require!(fee_bps <= MAX_FEE_BPS, PolanaError::InvalidFee);

    // Derive the vault PDA bump now so withdrawals can sign vault → user later.
    let (_vault, vault_bump) = Pubkey::find_program_address(&[VAULT_SEED], ctx.program_id);

    let config = &mut ctx.accounts.config;
    config.admin = admin;
    config.operator = operator;
    config.fee_bps = fee_bps;
    config.fees_accrued = 0;
    config.bump = ctx.bumps.config;
    config.vault_bump = vault_bump;

    Ok(())
}
