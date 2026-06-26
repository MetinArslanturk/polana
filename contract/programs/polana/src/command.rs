//! On-chain verification of user-signed ed25519 commands (CLAUDE.md §4 hardened).
//!
//! The operator submits balance-mutating instructions (`place_bet`, `withdraw`),
//! but it must attach an **ed25519 sig-verify instruction** immediately before
//! the program instruction. The native ed25519 program checks the signature; this
//! module introspects the Instructions sysvar to confirm that the verified
//! `{user, action, market, side, amount, nonce, expiry}` message is exactly what
//! this instruction is acting on. Combined with the per-user `nonce` (replay) and
//! `expiry` checks in the handlers, the operator cannot move a user's funds
//! without a fresh, valid, user-signed command.

use anchor_lang::prelude::*;
use solana_instructions_sysvar::get_instruction_relative;

use crate::constants::{COMMAND_DOMAIN, ED25519_PROGRAM_ID};
use crate::error::PolanaError;
use crate::state::Side;

/// Command kinds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CommandAction {
    Bet,
    Withdraw,
}

impl CommandAction {
    fn as_str(self) -> &'static str {
        match self {
            CommandAction::Bet => "bet",
            CommandAction::Withdraw => "withdraw",
        }
    }
}

/// Build the canonical message a user signs for a command.
///
/// It is a **human-readable UTF-8 string** (not a packed binary blob) so wallets
/// will sign it via `signMessage` and the user can read what they authorize. The
/// signer and verifier both call this exact function, so the bytes can't diverge.
/// Every field that scopes the command is included, so a signature for one command
/// can never be replayed as another. `market`/`side` are `-` when not applicable
/// (withdraw). Example:
///
/// ```text
/// POLANA_CMD_V1
/// action: bet
/// user: 6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp
/// market: 1
/// side: yes
/// amount: 1000000000
/// nonce: 0
/// expiry: 1900000000
/// ```
pub fn build_command_message(
    action: CommandAction,
    user: &Pubkey,
    market_id: u64,
    side: Option<Side>,
    amount: u64,
    nonce: u64,
    expiry: i64,
) -> Vec<u8> {
    let side_str = match side {
        Some(Side::Yes) => "yes",
        Some(Side::No) => "no",
        None => "-",
    };
    let market_str = match side {
        // withdraw carries no market/side
        None => "-".to_string(),
        Some(_) => market_id.to_string(),
    };
    format!(
        "{COMMAND_DOMAIN}\naction: {}\nuser: {}\nmarket: {}\nside: {}\namount: {}\nnonce: {}\nexpiry: {}",
        action.as_str(),
        user,
        market_str,
        side_str,
        amount,
        nonce,
        expiry,
    )
    .into_bytes()
}

/// Confirm the instruction immediately preceding the current one is an ed25519
/// sig-verify instruction that verified `expected_msg` signed by `user`.
///
/// We require the ed25519 instruction to be self-contained (offsets reference its
/// own data) and to carry exactly one signature. The native program has already
/// checked the signature's validity by the time this runs; here we only bind the
/// verified pubkey + message to this program's intent.
pub fn verify_ed25519_command(
    instructions_sysvar: &AccountInfo,
    user: &Pubkey,
    expected_msg: &[u8],
) -> Result<()> {
    let ix = get_instruction_relative(-1, instructions_sysvar)
        .map_err(|_| error!(PolanaError::MissingEd25519Instruction))?;

    require_keys_eq!(
        ix.program_id,
        ED25519_PROGRAM_ID,
        PolanaError::MissingEd25519Instruction
    );

    let data = &ix.data;
    // Header: num_signatures(1) + padding(1) + one offsets struct(14) = 16 bytes min.
    require!(data.len() >= 16, PolanaError::InvalidCommand);
    require!(data[0] == 1, PolanaError::InvalidCommand);

    let read_u16 = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]);
    // Ed25519SignatureOffsets layout starts at byte 2.
    let sig_ix_idx = read_u16(4);
    let pk_offset = read_u16(6) as usize;
    let pk_ix_idx = read_u16(8);
    let msg_offset = read_u16(10) as usize;
    let msg_size = read_u16(12) as usize;
    let msg_ix_idx = read_u16(14);

    // u16::MAX means "this same instruction" — require the data be self-contained.
    require!(
        sig_ix_idx == u16::MAX && pk_ix_idx == u16::MAX && msg_ix_idx == u16::MAX,
        PolanaError::InvalidCommand
    );

    require!(
        data.len() >= pk_offset.saturating_add(32),
        PolanaError::InvalidCommand
    );
    require!(
        data.len() >= msg_offset.saturating_add(msg_size),
        PolanaError::InvalidCommand
    );

    let signed_pubkey = &data[pk_offset..pk_offset + 32];
    require!(signed_pubkey == user.as_ref(), PolanaError::Unauthorized);

    let signed_msg = &data[msg_offset..msg_offset + msg_size];
    require!(signed_msg == expected_msg, PolanaError::InvalidCommand);

    Ok(())
}
