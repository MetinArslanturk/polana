use anchor_lang::prelude::*;

// --- PDA seeds (CLAUDE.md §5) ---
pub const CONFIG_SEED: &[u8] = b"config";
pub const VAULT_SEED: &[u8] = b"vault";
pub const MARKET_SEED: &[u8] = b"market";
pub const BALANCE_SEED: &[u8] = b"balance";
pub const POSITION_SEED: &[u8] = b"pos";

/// Protocol fee cap (10%). v1 runs at 0 bps; the field exists so a fee can be
/// switched on later without a migration (CLAUDE.md §3).
pub const MAX_FEE_BPS: u16 = 1_000;

/// Basis-points denominator.
pub const BPS_DENOMINATOR: u128 = 10_000;

/// Domain tag prefixed to every signed command message so a signature for one
/// purpose can never be replayed as another (CLAUDE.md §4 hardened model).
/// The command message is a human-readable UTF-8 string (so wallets will sign it
/// via `signMessage` and the user can read what they authorize); this is the first line.
pub const COMMAND_DOMAIN: &str = "POLANA_CMD_V1";

/// The ed25519 signature-verification native program.
pub const ED25519_PROGRAM_ID: Pubkey = pubkey!("Ed25519SigVerify111111111111111111111111111");

/// The Instructions sysvar (introspected to confirm the ed25519 command).
pub const INSTRUCTIONS_SYSVAR_ID: Pubkey =
    pubkey!("Sysvar1nstructions1111111111111111111111111");
