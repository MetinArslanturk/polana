# Polana

A minimalist, custodial Polymarket-style **prediction market on Solana**. Training project.

Binary parimutuel markets (YES/NO pools, winners take the losers' stake). Users connect a wallet,
deposit funds, and sign *commands* — the backend operator submits all on-chain transactions.

- `contract/` — Anchor program (on-chain logic, vault, parimutuel payout)
- `backend/` — Rust + Tokio + Axum + sqlx + PostgreSQL (API, SIWS auth, chain operator, cache)
- `frontend/` — React + Vite + React Router + Tailwind + Jotai (UI, wallet, admin panel)

> **See [CLAUDE.md](CLAUDE.md) for the full architecture, custody/trust model, and the phased
> roadmap.** Each folder also has its own `CLAUDE.md` / `README.md` with scoped detail.

Cluster: **localnet → devnet. Never mainnet.**

---

## Prerequisites

| Tool | Version | Used by |
|------|---------|---------|
| Rust + Cargo | stable (built on 1.96) | backend, contract |
| Node + npm | 20+ | frontend |
| Docker *(or local Postgres)* | any | backend database |
| Solana CLI (Agave) | 4.x | contract deploy, local validator |
| Anchor (via `avm`) | 1.0.x | contract build/test |
| `sqlx-cli` *(optional)* | 0.8 | only to change SQL queries |

The backend **builds without a database** (it uses the committed `.sqlx/` offline query cache); a
running Postgres is only needed at runtime. Likewise, the backend runs **read-only** until the
Solana chain env vars are set.

---

## Quick start

Run the services in order: **database → backend → frontend**. (The Solana program is only needed
for the money-moving flows; market reads + login work without it.)

### 1. Database (Postgres)

```bash
docker run --name polana-pg \
  -e POSTGRES_USER=polana -e POSTGRES_PASSWORD=polana -e POSTGRES_DB=polana \
  -p 127.0.0.1:5432:5432 -d postgres:16
```

Migrations run automatically on backend startup.

### 2. Solana program (optional — needed for deposit/bet/withdraw/admin)

```bash
cd contract
NO_DNA=1 anchor build                 # → target/deploy/polana.{so,-keypair.json}
cargo test --manifest-path programs/polana/Cargo.toml   # LiteSVM unit tests

# in a separate terminal: a local validator
solana-test-validator --reset

# deploy (program id matches declare_id!)
solana airdrop 100 --url http://127.0.0.1:8899
solana program deploy --url http://127.0.0.1:8899 \
  --program-id target/deploy/polana-keypair.json target/deploy/polana.so

# an operator keypair for the backend, funded on localnet
# (created here in contract/; the backend points at it by path — no copy needed)
solana-keygen new -o operator.json
solana airdrop 100 "$(solana-keygen pubkey operator.json)" --url http://127.0.0.1:8899
```

### 3. Backend (Axum API)

```bash
cd backend
cp .env.example .env        # set DATABASE_URL + JWT_SECRET (and chain vars, below)
cargo run                   # → http://127.0.0.1:8080
curl localhost:8080/health  # {"service":"polana-backend","status":"ok","chain":<bool>}
```

### 4. Frontend (Vite)

```bash
cd frontend
npm install
npm run dev                 # → http://localhost:5173
```

Open <http://localhost:5173>. The market list and SIWS login work immediately; deposit/bet/
withdraw/claim need the program deployed (step 2) and a browser wallet (see **Notes**).

---

## Environment variables

### backend (`backend/.env`)

| Var | Required | Default | Purpose |
|-----|----------|---------|---------|
| `DATABASE_URL` | **yes** | — | Postgres connection (`postgres://polana:polana@localhost:5432/polana`) |
| `JWT_SECRET` | **yes** | — | HS256 secret for session tokens (use a long random value) |
| `HOST` / `PORT` | no | `127.0.0.1` / `8080` | HTTP bind address |
| `ADMIN_PUBKEYS` | no | empty | comma-separated base58 wallets allowed to use `/admin/*` |
| `RUST_LOG` | no | `polana_backend=info,…` | tracing filter |
| `RPC_URL` | chain¹ | — | Solana RPC (`http://127.0.0.1:8899` for localnet) |
| `PROGRAM_ID` | chain¹ | — | deployed program id (`6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp`) |
| `OPERATOR_KEYPAIR` | chain¹ | — | path to the operator keypair JSON (the on-chain authority) — **secret** |

¹ **Chain vars are all-or-nothing.** Set `RPC_URL` + `PROGRAM_ID` + `OPERATOR_KEYPAIR` together to
enable the operator (deposit/bet/withdraw/admin/claim); leave them unset to run read-only.
On first startup with chain enabled, the backend auto-initializes the program `Config` (operator =
on-chain admin). To use the **admin panel**, also add your login wallet to `ADMIN_PUBKEYS`.

`OPERATOR_KEYPAIR` is a **path resolved relative to the `backend/` directory** (where you run
`cargo run`) — so just point it at the keypair you made in step 2; **no copy needed**.

Example chain block for `backend/.env` (localnet, keypair created in `contract/`):

```env
RPC_URL=http://127.0.0.1:8899
PROGRAM_ID=6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp
OPERATOR_KEYPAIR=../contract/operator.json
ADMIN_PUBKEYS=<your-wallet-pubkey-base58>
```

### frontend (`frontend/.env.local`)

| Var | Required | Default | Purpose |
|-----|----------|---------|---------|
| `VITE_API_URL` | no | `http://localhost:8080` | backend REST API base URL |

### contract

No env file. Conventions: prefix Solana CLI with `NO_DNA=1`; default to localnet/devnet.

---

## End-to-end demo (one command)

With the program built (`anchor build`), this starts a validator, deploys, funds an operator, and
runs the full flow (deposit → bet both sides → resolve → claim → withdraw, plus the refund edge
case) — no database or frontend needed:

```bash
./scripts/e2e-localnet.sh
```

---

## Build / test / lint per project

```bash
# contract
cd contract && NO_DNA=1 anchor build && cargo test --manifest-path programs/polana/Cargo.toml

# backend (builds offline via .sqlx; tests need no DB)
cd backend && cargo build && cargo clippy --all-targets && cargo test
#   after changing SQL: DATABASE_URL=… cargo sqlx prepare   (needs sqlx-cli)

# frontend
cd frontend && npm run build && npm run lint && npm run format
```

---

## Notes

- **Custody/trust (hardened):** users never call the program directly. They sign off-chain
  *command* messages (bets/withdrawals) and one real *deposit* transaction; the backend operator
  submits everything, and the program verifies the user's ed25519 command on-chain. See
  [CLAUDE.md](CLAUDE.md) §4.
- **Money is integer lamports** everywhere (strings over the wire, `bigint`/`u64` for math).
- **Browser wallet:** connect/SIWS and bet/withdraw use message signing (cluster-agnostic);
  deposit is a real transaction the wallet signs and the backend submits to its RPC. Real wallets
  (Phantom/Solflare) don't support localnet, so for full in-browser testing use **devnet**; the
  `scripts/e2e-localnet.sh` flow exercises everything on localnet without a browser.
- **Never mainnet.**
