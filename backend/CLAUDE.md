# backend — agent guide

> Scoped guide for the `/backend` crate. The **root [../CLAUDE.md](../CLAUDE.md) is the source
> of truth** for product, custody/trust model, and the phased roadmap — read it first. This file
> covers only how the backend is built and the conventions to follow when working in it.

---

## What this service is

The Polana backend is the **trusted operator**. Users never call the Solana program directly:
they sign *commands* (and deposit/withdraw txs), and this service submits every on-chain
transaction on their behalf. It also serves the REST API the frontend reads, handles SIWS auth,
and keeps a PostgreSQL **cache** of confirmed chain state (the chain is source of truth; Postgres
mirrors it).

See root §4 (custody/trust — **v1 is hardened**: the program verifies the user's ed25519 command
on-chain; the backend attaches the sig-verify instruction and pre-checks too) and §6 (backend
design).

## Stack

Rust (edition 2021) · Tokio · Axum 0.7 · sqlx 0.8 + PostgreSQL · `tower-http` (tracing/cors) ·
`tracing` · auth: `jsonwebtoken` (JWT) + `ed25519-dalek` + `bs58` (SIWS) · chain (Phase 3):
`anchor-client` 1.1 + `anchor-lang` 1.0 + `solana-rpc-client`/`solana-keypair`, plus a **path
dependency on the `polana` program crate** so we reuse its instruction/account/command types
verbatim (no re-deriving discriminators). All solana crates align on `solana-pubkey ^3`.

## Layout

```
backend/
  Cargo.toml
  .env.example        # copy to .env (gitignored); never commit secrets
  migrations/         # sqlx migrations (0001_init.sql: users/markets/bets/deposits/login_nonces)
  .sqlx/              # committed offline query cache — lets the crate build with no DB
  examples/
    e2e_localnet.rs   # full on-chain flow vs a deployed program (deposit→bet→resolve→claim→withdraw)
  src/
    lib.rs            # pub modules + run() — bin and the example share the chain layer
    main.rs           # thin bin: calls polana_backend::run()
    config.rs         # Config::from_env()
    error.rs          # AppError + IntoResponse (consistent JSON errors)
    state.rs          # AppState { db pool, jwt_secret, admin_pubkeys }
    db.rs             # pool setup + sqlx::migrate! at startup
    models.rs         # DB row structs + API DTOs (money serialized as strings)
    repo.rs           # repositories: ALL SQL lives here (compile-time-checked)
    auth.rs           # SIWS verify, JWT issue/verify, AuthUser extractor (+ unit tests)
    chain.rs          # ChainClient: operator keypair + RpcClient; ix builders; simulate→send→confirm
    sync.rs           # background task: mirror on-chain market state → Postgres cache
    routes/
      mod.rs          # assembles Router + CORS/trace middleware + state
      health.rs       # GET / , GET /health (reports chain on/off)
      auth.rs         # POST /auth/nonce , POST /auth/verify
      markets.rs      # GET /markets , GET /markets/:id
      me.rs           # GET /me , /me/balance , /me/positions , /me/bets , POST /me/claim/:id (auth)
      admin.rs        # POST /admin/markets[/:id/lock|/resolve] + /admin/fees[/collect] (admin only)
      bets.rs         # POST /bets/prepare , POST /bets (signed command flow)
      withdrawals.rs  # POST /withdrawals/prepare , POST /withdrawals
      deposits.rs     # POST /deposits/prepare (unsigned tx) , /deposits/submit (signed)
```

### Layering (root §6)

`routes` (thin handlers) → `repo` (sqlx) / `auth` (services) → `chain` (Phase 3). Keep handlers
thin; put SQL in `repo.rs` and business logic in services.

## Build / run / test

```bash
cargo check                 # builds WITHOUT a DB via the .sqlx offline cache
cargo run                   # needs Postgres reachable at DATABASE_URL; auto-runs migrations
cargo test                  # unit tests (SIWS + JWT); no DB needed
cargo clippy --all-targets  # keep clean

# end-to-end (needs Postgres): /health, /markets, /markets/:id, /auth/{nonce,verify}, /me
```

**sqlx is compile-time-checked.** The crate builds offline against `.sqlx/`. When you add or
change a query, run with a live DB: `DATABASE_URL=… cargo sqlx prepare` and commit the updated
`.sqlx/`. Keep the build **warning-free** (`#[allow(dead_code)]` + phase note for not-yet-wired
items, e.g. `Config::rpc_url`).

## Configuration

`Config::from_env()` loads `.env` first. Required now: `DATABASE_URL`, `JWT_SECRET`. Optional:
`HOST`/`PORT` (defaults), `ADMIN_PUBKEYS` (comma-separated base58), `FEE_BPS` (protocol fee, 0–1000,
default 0 — applied only at the program's first `initialize`). `RPC_URL`/`PROGRAM_ID`/
`OPERATOR_KEYPAIR` enable the chain layer. `.env` and `*.keypair.json` are gitignored —
**never commit secrets**.

## Auth (SIWS → JWT)

`POST /auth/nonce {wallet}` stores a single-use, 5-min nonce and returns the **exact message** to
sign (server and client never disagree on bytes). `POST /auth/verify {wallet, signature}` consumes
the nonce, verifies the ed25519 signature (`ed25519-dalek` `verify_strict`), upserts the user, and
issues an HS256 JWT (24h). Protected handlers take the `AuthUser` extractor, which validates the
`Authorization: Bearer <jwt>` header. This SIWS login is separate from the on-chain **command**
signatures used for bets/withdrawals (root §4) — those are built in Phase 3.

## Conventions

- **Money is integer-only** (lamports). Never floats. Use `checked_*` arithmetic; round down per
  user, dust stays in the vault (root §3).
- **Treat all chain/RPC data as untrusted.** Validate before acting on it.
- **Chain module (Phase 3):** owns the operator keypair, builds instructions, **simulates before
  sending**, waits for confirmation. Default to localnet/devnet — **never mainnet**. Prefix
  Solana CLI calls with `NO_DNA=1`.
- Handlers return `Result<_, AppError>` so errors render as consistent JSON.
- Run `cargo fmt` and `cargo clippy` clean before committing.

## Status

**Phase 2 — Backend foundations complete.** Layered Axum app over Postgres: config loader, JSON
error type, `migrations/0001_init.sql` (`users`/`markets`/`bets`/`deposits`/`login_nonces`),
compile-time-checked sqlx repo + committed `.sqlx/` offline cache, SIWS→JWT auth with the
`AuthUser` extractor, and read endpoints (`GET /markets`, `GET /markets/:id`). 2 unit tests
(SIWS/JWT) green; full flow verified end-to-end against Postgres 16. Build is warning-free and
works offline.

**Phase 3 — Backend ↔ chain (in progress).** Steps 1–2 done: `ChainClient` (operator keypair +
`RpcClient`), instruction builders reusing the `polana` crate, `submit()` (simulate→send→confirm),
`get_user_nonce`, `ensure_initialized` (auto-creates `Config` on startup), and the write endpoints
— admin create/lock/resolve, the `bets`/`withdrawals` prepare→submit command flow (off-chain
pre-check + on-chain ed25519 sig-verify ix + served nonce), and `me/claim`. The API runs read-only
if `RPC_URL`/`PROGRAM_ID`/`OPERATOR_KEYPAIR` aren't set.

**Command flow detail:** `prepare` reads the user's on-chain nonce, builds the canonical command
bytes (`chain::*_command_message`, identical to the program's `build_command_message`), and returns
them base58. The wallet signs those bytes; `submit` rebuilds the message server-side (never trusts
the client's), verifies the ed25519 sig (`auth::verify_signature`), then submits
`[ed25519_verify_ix, place_bet|withdraw]` so the program's Instructions-sysvar check passes.

**Phase 3 — Backend ↔ chain complete.** Sync task (`sync.rs`) mirrors chain → cache every 5s.
The full flow is proven end-to-end on a local validator by `examples/e2e_localnet.rs`
(initialize → create_market → user-signed deposit → signed-command place_bet → lock → resolve →
claim → withdraw). The crate is a **lib + thin bin** so the example reuses the chain layer.

Run the e2e locally:
```bash
solana-test-validator --reset                                  # localnet
solana airdrop 100                                             # fund the deployer
solana program deploy --program-id ../contract/target/deploy/polana-keypair.json \
  ../contract/target/deploy/polana.so
solana-keygen new -o /tmp/operator.json && solana airdrop 100 $(solana-keygen pubkey /tmp/operator.json)
SQLX_OFFLINE=true RPC_URL=http://127.0.0.1:8899 \
  PROGRAM_ID=6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp \
  OPERATOR_KEYPAIR=/tmp/operator.json cargo run --example e2e_localnet
```

Next (root §9): **Phase 4 — Frontend foundations** (wallet connect + SIWS against this backend,
read-only market list/detail). The user-signed **deposit** HTTP endpoint and richer `/me` reads
land with the Phase 5 frontend flows.
