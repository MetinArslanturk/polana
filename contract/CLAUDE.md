# contract — agent guide

> Scoped guide for the `/contract` Anchor workspace. The **root [../CLAUDE.md](../CLAUDE.md) is
> the source of truth** for product, custody/trust model, parimutuel design, and the phased
> roadmap — read it first (especially **§5 on-chain program design** and **§4 custody/trust**).
> This file covers only how the program is built/tested and the conventions to follow here.

## What this is

The Solana program that is the **source of truth** for funds and bets. It holds the vault, markets,
per-user balances, and positions, and computes parimutuel payouts. The backend operator submits
all transactions; **v1 is hardened** — balance-mutating instructions must verify the user's
ed25519 **command** on-chain (Instructions sysvar check + per-user `nonce` replay protection +
command `expiry`). See root §4 and §5.

## Stack & layout

Anchor 1.0.x · Solana CLI 4.x (Agave) · Rust (sbpf toolchain pinned by `rust-toolchain.toml`) ·
**LiteSVM** for unit tests · **Surfpool** for local integration.

```
contract/
  Anchor.toml                 # toolchain, program ids, provider, test script (= cargo test)
  Cargo.toml                  # workspace
  rust-toolchain.toml         # pins the build toolchain
  programs/polana/
    Cargo.toml                # anchor-lang dep + litesvm dev-deps
    src/
      lib.rs                  # declare_id! + #[program] entry; wires instruction handlers
      constants.rs            # PDA seeds, etc.
      error.rs                # custom program errors
      state.rs                # account structs (Config, Market, UserBalance, Position, Vault)
      instructions.rs         # re-exports instruction modules
      instructions/*.rs       # one module per instruction (Accounts ctx + handler)
    tests/*.rs                # LiteSVM tests (loads target/deploy/polana.so via include_bytes)
```

Program id: `6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp` (localnet).

## Build / test

```bash
NO_DNA=1 anchor build                                    # → target/deploy/polana.so + target/idl/polana.json
cargo test --manifest-path programs/polana/Cargo.toml    # LiteSVM unit tests (fast, in-process)
NO_DNA=1 anchor test                                     # build + tests
NO_DNA=1 surfpool start                                  # local validator for integration (later)
```

LiteSVM tests `include_bytes!("../../../target/deploy/polana.so")`, so **run `anchor build`
before `cargo test`** when the program changed. First build fetches the pinned sbpf toolchain
(slow once, then cached).

## Conventions (root §5/§10)

- **Always** prefix Solana CLI with `NO_DNA=1`. **Simulate before sending. Never mainnet.**
- **Money is integer-only** (lamports). Use `checked_*` arithmetic; round down per user, dust
  stays in the vault.
- **Security checklist on every instruction:** validate account owners & PDA seeds; check signer
  constraints; guard overflow; prevent double-claim (`Position.claimed`); validate state
  transitions (no bet on Locked/Resolved, no resolve twice). Treat all chain/RPC data as untrusted.
- **Hardened command verification (Phase 1 requirement):** `place_bet`/`withdraw` verify a
  user-signed ed25519 command via the Instructions sysvar and bump the per-user `nonce`. Build
  this in from the start — don't ship the operator-only shortcut.
- Keep accounts minimal (root §5). Generate/commit the IDL in Phase 1.

## Status

**Phase 1 — Program core complete.** All accounts and 9 instructions implemented; hardened
ed25519 command verification (`src/command.rs`) for `place_bet`/`withdraw` (Instructions-sysvar
introspection + per-user `nonce` + `expiry`); parimutuel payout (`u128`, `checked_*`) with the
no-winning-side refund rule. 10 LiteSVM tests in `tests/flow.rs` cover the happy path, the refund
edge case, the protocol fee, and every command guard. IDL committed to `idl/`.

**Phase 8 (partial) — protocol fee.** `Config.fees_accrued` + `collect_fees(amount)` (admin-only,
vault→recipient via the vault PDA, bounded by `fees_accrued`). `resolve_market` takes the fee off
the top (`total_pool·fee_bps/10000`, **skipped on refunds**) and sets `payout_remaining` to the
distributable pool; `claim`'s fee math is unchanged and stays consistent. The vault invariant now
includes `+ Config.fees_accrued`. Fee proven on Surfpool via `scripts/surfpool-integration.sh`.

Key implementation notes for future work:
- **Vault** is a *system-owned* PDA (`["vault"]`) holding lamports only — never a data account.
  Deposits CPI-transfer in (user signs); withdrawals sign out with `invoke_signed(["vault", bump])`.
  Draining it to exactly 0 garbage-collects the account (fine; it refills on the next deposit).
- **Command message** is a **human-readable UTF-8 string** (`build_command_message`, e.g.
  `POLANA_CMD_V1\naction: bet\nuser: <base58>\nmarket: 1\nside: yes\namount: …\nnonce: …\nexpiry: …`).
  Text (not a binary blob) so browser wallets will `signMessage` it. The backend reproduces it via
  the same fn and attaches the ed25519 sig-verify ix **immediately before** the program ix (the
  program reads `get_instruction_relative(-1)`). Changing the format requires a redeploy.
- `nonce` is per-`UserBalance`, consumed by `place_bet`/`withdraw`; the backend must serve the
  current nonce and increment its mirror after confirmation.
- `claim` is operator-signed (only ever credits the position owner). It **closes the `Position`**
  on success (rent → operator) and draws down `Market.payout_remaining`; double-claim is impossible
  because the account is gone. Losers (zero payout) hit `NothingToClaim` and their Position stays.
- **Vault invariant** (enforced by construction, asserted in tests):
  `vault == Σ UserBalance.balance + Σ unresolved (yes_pool+no_pool) + Σ resolved payout_remaining`.
  Every new instruction must preserve it — never credit a balance without a matching
  deposit/pool, never pay out more than the pool. Pool fields stay frozen at resolve (the payout
  ratio needs them); `payout_remaining` is the live liability counter.

Next (root §9): **Phase 2 — Backend foundations** (the backend then wires these instructions in
Phase 3, including building the ed25519 command ix).
