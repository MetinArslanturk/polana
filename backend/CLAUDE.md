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

Rust (edition 2021) · Tokio · Axum 0.7 · sqlx + PostgreSQL · `anchor-client` + `solana-sdk` ·
`tower-http` (tracing/cors) · `tracing` · SIWS → JWT auth.

sqlx, Solana, and auth dependencies are **added per phase** — they are not in `Cargo.toml` yet.

## Layout

```
backend/
  Cargo.toml
  .env.example        # copy to .env (gitignored); never commit secrets
  src/
    main.rs           # entrypoint: load config, build router, serve
    config.rs         # Config::from_env() — typed view of the environment
    error.rs          # AppError + IntoResponse (consistent JSON errors)
    routes/
      mod.rs          # assembles the Router + shared middleware
      health.rs       # GET / and GET /health
```

### Target layering (root §6) — grows as phases land

`routes` → `handlers` → `services` (business logic) → `repositories` (sqlx) + `chain` (Solana
client). **Keep handlers thin.** Only `routes/` exists today; add the other modules when the
phase that needs them arrives — don't scaffold empty layers ahead of time.

## Build / run / test

```bash
cargo check                 # fast type-check
cargo build                 # debug build
cargo run                   # starts the server on HOST:PORT (default 127.0.0.1:8080)
cargo test                  # (no tests yet)

# smoke test
curl localhost:8080/health  # -> {"service":"polana-backend","status":"ok"}
```

Keep the build **warning-free**. Fields/types reserved for a later phase carry an explicit
`#[allow(dead_code)]` with a comment naming the phase; remove the allow when the code is wired.

## Configuration

All config comes from the environment via `Config::from_env()`, which loads `.env` first
(`dotenvy`, best-effort). Only `HOST`/`PORT` have defaults today; `DATABASE_URL`, `RPC_URL`,
`PROGRAM_ID`, `OPERATOR_KEYPAIR`, `JWT_SECRET`, `ADMIN_PUBKEYS` are declared `Option` and become
required as their phase lands. `.env` and `*.keypair.json` are gitignored — **never commit
secrets** (operator keypair, JWT secret).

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

**Phase 0 — done for the backend.** Axum skeleton (`config`, `error`, `routes/health`),
`.env.example`, `cargo check` green and warning-free, server boots and serves `/` + `/health`.

Next (root §9): **Phase 2 — Backend foundations**: layered error handling + config loader (config
loader exists), Postgres + sqlx migrations (`users`/`markets`/`bets`/`deposits`), SIWS auth
(nonce → verify → JWT) + auth middleware, and read endpoints `GET /markets`, `GET /markets/:id`
from the DB.
