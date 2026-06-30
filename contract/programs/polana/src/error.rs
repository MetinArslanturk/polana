use anchor_lang::prelude::*;

#[error_code]
pub enum PolanaError {
    #[msg("Fee exceeds the maximum allowed basis points")]
    InvalidFee,
    #[msg("Signer is not authorized for this action")]
    Unauthorized,
    #[msg("Amount must be greater than zero")]
    AmountZero,
    #[msg("Arithmetic overflow")]
    Overflow,
    #[msg("Lock timestamp must be in the future")]
    LockTimeInPast,
    #[msg("Market is not open for betting")]
    MarketNotOpen,
    #[msg("Betting is closed (past the lock time)")]
    BettingClosed,
    #[msg("Market is not locked")]
    MarketNotLocked,
    #[msg("Market is not resolved")]
    NotResolved,
    #[msg("Insufficient unstaked balance")]
    InsufficientBalance,
    #[msg("Command nonce does not match the expected user nonce")]
    InvalidNonce,
    #[msg("Command has expired")]
    CommandExpired,
    #[msg("Missing or malformed ed25519 command instruction")]
    MissingEd25519Instruction,
    #[msg("Signed command does not match the requested action")]
    InvalidCommand,
    #[msg("Nothing to claim for this position")]
    NothingToClaim,
    #[msg("Requested fee amount exceeds the accrued protocol fees")]
    InsufficientFees,
}
