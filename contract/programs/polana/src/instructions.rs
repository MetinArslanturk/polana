// Each instruction lives in its own module. The `#[program]` macro needs the
// glob re-exports (they surface the macro-generated `__client_accounts_*`
// modules at the crate root). The globs also re-export each module's `handler`,
// which collides harmlessly — lib.rs calls handlers fully-qualified, so we allow
// the ambiguous glob re-export rather than hand-maintaining explicit lists.
#![allow(ambiguous_glob_reexports)]

pub mod claim;
pub mod collect_fees;
pub mod create_market;
pub mod deposit;
pub mod initialize;
pub mod lock_market;
pub mod place_bet;
pub mod resolve_market;
pub mod withdraw;

pub use claim::*;
pub use collect_fees::*;
pub use create_market::*;
pub use deposit::*;
pub use initialize::*;
pub use lock_market::*;
pub use place_bet::*;
pub use resolve_market::*;
pub use withdraw::*;
