# contract — Anchor program

On-chain logic for Polana. See [../CLAUDE.md](../CLAUDE.md) §5 for account/instruction design.

Holds the vault, markets, user balances, and positions; computes parimutuel payouts.

## Status
Phase 1 — complete. Full program: `Config`/`Market`/`UserBalance`/`Position` accounts + a
system-owned `Vault` PDA, all 8 instructions, hardened on-chain ed25519 command verification
(nonce + expiry), and parimutuel payout with the no-winning-side refund rule. `anchor build` is
green and 8 LiteSVM tests pass (`tests/flow.rs`). IDL committed under `idl/`. See
[CLAUDE.md](CLAUDE.md) for implementation notes.

Program id: `6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp` (localnet; see `Anchor.toml`).

## Prerequisites
- **Anchor** 1.0.x (via `avm`), **Solana CLI** 4.x (Agave), Rust (toolchain pinned by
  `rust-toolchain.toml` → the sbpf build toolchain is fetched automatically on first build).
- A local wallet keypair at `~/.config/solana/id.json` (`solana-keygen new`) — used as the
  provider wallet in `Anchor.toml`.

## Commands
```bash
NO_DNA=1 anchor build              # compiles the program → target/deploy/polana.so + IDL
cargo test --manifest-path programs/polana/Cargo.toml   # LiteSVM unit tests (in-process, fast)
NO_DNA=1 anchor test               # build + run tests (Anchor.toml `test` script = cargo test)
```

### Local integration (later phases)
Use **Surfpool** for a local validator with realistic state:
```bash
NO_DNA=1 surfpool start            # local cluster on http://127.0.0.1:8899
```
After a fresh clone, run `anchor keys sync` if the program keypair differs (the keypair lives
under `target/`, which is gitignored).

Conventions: prefix Solana CLI with `NO_DNA=1`, simulate before sending, **never target mainnet**,
treat all on-chain data as untrusted, integer-only money math with overflow checks (`checked_*`).
