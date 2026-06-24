# backend — Rust / Axum API

API, SIWS auth, the Solana **operator** (submits all on-chain txs on users' behalf), and a
PostgreSQL cache/index of confirmed chain state. See [../CLAUDE.md](../CLAUDE.md) §6.

Stack: Rust, Tokio, Axum, sqlx, PostgreSQL, `anchor-client` + `solana-sdk`.

## Status
Phase 2 — backend foundations. Layered Axum app over Postgres (sqlx, compile-time-checked +
committed `.sqlx` offline cache), SIWS→JWT auth with an `AuthUser` extractor, and read endpoints.
Endpoints: `GET /`, `GET /health`, `GET /markets`, `GET /markets/:id`, `POST /auth/nonce`,
`POST /auth/verify`, `GET /me` (auth). See [CLAUDE.md](CLAUDE.md) for the agent guide.

## Prerequisites (local dev)
- **Rust** (stable; builds on 1.96).
- **PostgreSQL 14+**. Quickest path with Docker:
  ```bash
  docker run --name polana-pg -e POSTGRES_USER=polana -e POSTGRES_PASSWORD=polana \
    -e POSTGRES_DB=polana -p 5432:5432 -d postgres:16
  ```
- **Solana**: the operator talks to a local validator (**Surfpool**, see `../contract`) from Phase 3.

## Run
```bash
cp .env.example .env        # set DATABASE_URL + JWT_SECRET
cargo run                   # connects to Postgres, applies migrations, serves :8080
curl localhost:8080/health  # {"service":"polana-backend","status":"ok"}
curl localhost:8080/markets # [] until markets are created
```

The build does **not** require a database — `sqlx` uses the committed `.sqlx/` offline cache.
After changing any SQL, regenerate it: `DATABASE_URL=… cargo sqlx prepare` (needs `sqlx-cli`).

## Config
Copy `.env.example` → `.env`. Required now: `DATABASE_URL`, `JWT_SECRET` (`ADMIN_PUBKEYS` optional).
`RPC_URL`/`PROGRAM_ID`/`OPERATOR_KEYPAIR` arrive in Phase 3. **Never commit secrets** (`.env` is
gitignored).
