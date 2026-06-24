# backend — Rust / Axum API

API, SIWS auth, the Solana **operator** (submits all on-chain txs on users' behalf), and a
PostgreSQL cache/index of confirmed chain state. See [../CLAUDE.md](../CLAUDE.md) §6.

Stack: Rust, Tokio, Axum, sqlx, PostgreSQL, `anchor-client` + `solana-sdk`.

## Status
Phase 0 — initialized. Axum skeleton (`config`, `error`, `routes/health`) builds clean and serves
`/` + `/health`. Next: Phase 2 (sqlx migrations, SIWS+JWT, read endpoints). See
[CLAUDE.md](CLAUDE.md) for the agent guide.

## Prerequisites (local dev)
- **Rust** (stable; the repo builds on 1.96). `cargo` only — no DB needed for Phase 0.
- **PostgreSQL 14+** (from Phase 2). Quickest path with Docker:
  ```bash
  docker run --name polana-pg -e POSTGRES_USER=polana -e POSTGRES_PASSWORD=polana \
    -e POSTGRES_DB=polana -p 5432:5432 -d postgres:16
  # then set DATABASE_URL=postgres://polana:polana@localhost:5432/polana in .env
  ```
- **Solana**: the backend operator talks to a local validator (**Surfpool**, see `../contract`)
  on `http://127.0.0.1:8899` from Phase 3.

## Run
```bash
cp .env.example .env        # optional; HOST/PORT have defaults
cargo run                   # http://127.0.0.1:8080
curl localhost:8080/health  # {"service":"polana-backend","status":"ok"}
```

## Config
Copy `.env.example` → `.env`. Required: `DATABASE_URL`, `RPC_URL`, `PROGRAM_ID`,
`OPERATOR_KEYPAIR`, `JWT_SECRET`, `ADMIN_PUBKEYS`. **Never commit secrets.**
