use anchor_lang::prelude::*;

/// Which side of a binary market a stake is on.
#[derive(AnchorSerialize, AnchorDeserialize, InitSpace, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Yes,
    No,
}

/// Market lifecycle (CLAUDE.md §3): Open → Locked → Resolved.
#[derive(AnchorSerialize, AnchorDeserialize, InitSpace, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarketStatus {
    Open,
    Locked,
    Resolved,
}

/// Singleton program configuration (PDA seed = ["config"]).
#[account]
#[derive(InitSpace)]
pub struct Config {
    /// Authority that creates and resolves markets.
    pub admin: Pubkey,
    /// Authority that submits balance-mutating txs on users' behalf.
    pub operator: Pubkey,
    /// Protocol fee in basis points (CLAUDE.md §3). Taken off the top of a
    /// resolved market's pool before the winning side is paid out.
    pub fee_bps: u16,
    /// Lamports of protocol fee accrued (at resolve) and sitting in the vault,
    /// awaiting `collect_fees`. Part of the vault invariant (see CLAUDE.md §3):
    /// `vault == Σ user_balances + Σ unresolved pools + Σ resolved payout_remaining + fees_accrued`.
    pub fees_accrued: u64,
    /// Bump for the Config PDA.
    pub bump: u8,
    /// Bump for the Vault PDA (used to sign vault → user transfers).
    pub vault_bump: u8,
}

/// A binary parimutuel market (PDA seed = ["market", market_id]).
#[account]
#[derive(InitSpace)]
pub struct Market {
    pub market_id: u64,
    pub creator: Pubkey,
    pub status: MarketStatus,
    /// Total lamports staked on YES.
    pub yes_pool: u64,
    /// Total lamports staked on NO.
    pub no_pool: u64,
    /// Set at resolution; `None` until then.
    pub winning_side: Option<Side>,
    /// Lamports still owed to claimers. Set to `yes_pool + no_pool` at resolve and
    /// drawn down by each `claim`. Lets the program self-audit the vault invariant:
    /// `vault == Σ user_balances + Σ unresolved pools + Σ resolved payout_remaining`.
    /// (The pool fields themselves stay frozen at resolution for the payout ratio.)
    pub payout_remaining: u64,
    /// Betting cut-off (unix seconds). Bets rejected at/after this time.
    pub lock_ts: i64,
    /// When the market was resolved (unix seconds); 0 until resolved.
    pub resolve_ts: i64,
    /// Number of distinct positions (bettors) in this market.
    pub total_bettors: u32,
    pub bump: u8,
}

/// A user's deposited-but-unstaked balance + replay nonce
/// (PDA seed = ["balance", user]).
#[account]
#[derive(InitSpace)]
pub struct UserBalance {
    pub owner: Pubkey,
    /// Unstaked lamports available to bet or withdraw.
    pub balance: u64,
    /// Monotonic counter; the next valid command must carry exactly this value.
    pub nonce: u64,
    pub bump: u8,
}

/// A user's stake in one market (PDA seed = ["pos", market_id, user]).
#[account]
#[derive(InitSpace)]
pub struct Position {
    pub market_id: u64,
    pub owner: Pubkey,
    pub yes_amount: u64,
    pub no_amount: u64,
    pub bump: u8,
}
// Note: there is no `claimed` flag — `claim` settles a position exactly once and
// then closes the account, so a second claim simply finds no account to read.
