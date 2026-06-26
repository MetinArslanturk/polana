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
  src/
    main.rs           # entrypoint: load config, connect+migrate DB, build router, serve
    config.rs         # Config::from_env()
    error.rs          # AppError + IntoResponse (consistent JSON errors)
    state.rs          # AppState { db pool, jwt_secret, admin_pubkeys }
    db.rs             # pool setup + sqlx::migrate! at startup
    models.rs         # DB row structs + API DTOs (money serialized as strings)
    repo.rs           # repositories: ALL SQL lives here (compile-time-checked)
    auth.rs           # SIWS verify, JWT issue/verify, AuthUser extractor (+ unit tests)
    chain.rs          # ChainClient: operator keypair + RpcClient (Phase 3; build/send next step)
    routes/
      mod.rs          # assembles Router + CORS/trace middleware + state
      health.rs       # GET / , GET /health
      auth.rs         # POST /auth/nonce , POST /auth/verify
      markets.rs      # GET /markets , GET /markets/:id
      me.rs           # GET /me (auth-gated)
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
`HOST`/`PORT` (defaults), `ADMIN_PUBKEYS` (comma-separated base58). `RPC_URL`/`PROGRAM_ID`/
`OPERATOR_KEYPAIR` land in Phase 3 (still `Option`). `.env` and `*.keypair.json` are gitignored —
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

**Phase 3 — Backend ↔ chain (in progress).** Step 1 done: `chain.rs` `ChainClient` (operator
keypair + nonblocking `RpcClient` + startup `health_check`), wired into `AppState.chain`
(optional). Remaining: instruction builders + simulate/send/confirm; command verification (attach
the ed25519 sig-verify ix + serve the per-user nonce); write endpoints; background sync task that
writes confirmed chain state into these tables.
