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

/// Command kinds. The byte value is part of the signed message.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CommandAction {
    Bet = 1,
    Withdraw = 2,
}

/// Length of the canonical command message (fixed layout, below).
const MSG_LEN: usize = 13 + 1 + 32 + 8 + 1 + 8 + 8 + 8; // = 79 (domain is 13 bytes)

/// Build the canonical bytes a user signs for a command.
///
/// Fixed layout (no length-prefixing, so signer and verifier cannot disagree):
/// `[ domain(13) | action(1) | user(32) | market_id(8 LE) | side(1) | amount(8 LE) | nonce(8 LE) | expiry(8 LE) ]`.
/// `side` is 0=YES, 1=NO, 255=N/A (withdraw). `market_id` is 0 for withdraw.
pub fn build_command_message(
    action: CommandAction,
    user: &Pubkey,
    market_id: u64,
    side: Option<Side>,
    amount: u64,
    nonce: u64,
    expiry: i64,
) -> Vec<u8> {
    let mut m = Vec::with_capacity(MSG_LEN);
    m.extend_from_slice(COMMAND_DOMAIN);
    m.push(action as u8);
    m.extend_from_slice(user.as_ref());
    m.extend_from_slice(&market_id.to_le_bytes());
    let side_byte = match side {
        Some(Side::Yes) => 0u8,
        Some(Side::No) => 1u8,
        None => 255u8,
    };
    m.push(side_byte);
    m.extend_from_slice(&amount.to_le_bytes());
    m.extend_from_slice(&nonce.to_le_bytes());
    m.extend_from_slice(&expiry.to_le_bytes());
    m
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
