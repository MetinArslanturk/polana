# Polana — Devnet deployment runbook

> Phase 8 runbook for deploying the full stack (program + backend + frontend) to
> **Solana devnet**. The root [CLAUDE.md](CLAUDE.md) is the source of truth for the
> architecture and custody/trust model. **Never deploy to mainnet** (CLAUDE.md §2).

There is a one-command helper for the program step:

```bash
scripts/deploy-devnet.sh          # build + deploy/upgrade the program to devnet
```

Everything below is the same flow, step by step, plus the backend/frontend wiring.

---

## 0. Prerequisites

- `solana` (Agave 4.x), `anchor` (1.0.x), `cargo`, `node` 22+, and a running
  **PostgreSQL** for the backend.
- A **deploy keypair** with devnet SOL. A fresh deploy of the ~320 KB program costs
  **~5 SOL** (rent for the program-data account); upgrades cost less.
  - Devnet airdrops are rate-limited: `solana airdrop 2 --url devnet` (repeat), or use
    the web faucet at <https://faucet.solana.com>.
- A separate **operator keypair** (the backend's on-chain authority). It pays gas for
  every user action, so it also needs a little devnet SOL (1–2 SOL is plenty).

```bash
solana config set --url https://api.devnet.solana.com
solana-keygen new -o ~/devnet-operator.json          # if you don't have one
solana airdrop 2 $(solana address -k ~/devnet-operator.json) --url devnet
```

---

## 1. Deploy the program

The program id is fixed by `declare_id!` and the committed keypair
`contract/target/deploy/polana-keypair.json` (`6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp`).
Keep that keypair safe — it is both the program id **and** the upgrade authority.

```bash
# one command (build + deploy/upgrade):
scripts/deploy-devnet.sh

# …or manually:
cd contract && NO_DNA=1 anchor build && cd ..
solana program deploy \
  --url https://api.devnet.solana.com \
  --program-id contract/target/deploy/polana-keypair.json \
  contract/target/deploy/polana.so
```

> **Upgrades** are the same `solana program deploy` command — it replaces the code at
> the existing program id (you must sign with the upgrade authority).

> ⚠️ **Account-layout changes need a fresh program (or migration).** Phase 8 added
> `Config.fees_accrued`, so a `Config` created by an *older* deployment can no longer be
> deserialized. For devnet, the simplest path is a fresh program id (`solana-keygen new
> -o contract/target/deploy/polana-keypair.json`, `anchor keys sync`, rebuild, deploy).
> A program with no prior `Config` just initializes cleanly on first backend boot.

---

## 2. Configure & run the backend

Point the backend at devnet (`backend/.env`, copied from `.env.example`):

```dotenv
DATABASE_URL=postgres://polana:polana@localhost:5432/polana
JWT_SECRET=<long-random-secret>

RPC_URL=https://api.devnet.solana.com
PROGRAM_ID=6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp
OPERATOR_KEYPAIR=/absolute/path/to/devnet-operator.json
FEE_BPS=0                       # optional protocol fee, 0–1000 bps (see CLAUDE.md §3)
ADMIN_PUBKEYS=<operator pubkey and/or your admin wallet, comma-separated>
```

```bash
cd backend && cargo run        # runs migrations, then `initialize` on first boot
```

On first boot the backend calls `initialize` (operator becomes the on-chain admin) with
`FEE_BPS`. `GET /health` should report `"chain": true`. The background sync task mirrors
on-chain market state into Postgres every 5s.

**Protocol fee operations** (admin only, JWT from SIWS login):

- `GET  /admin/fees`            → `{ fee_bps, fees_accrued }` (lamports as a string)
- `POST /admin/fees/collect`    → `{ amount: "<lamports>", recipient?: "<base58>" }`
  sweeps accrued fees from the vault to `recipient` (defaults to the operator wallet).

> `FEE_BPS` only takes effect at the **first** `initialize`. To change it later, deploy a
> fresh program (see the layout note above) so `Config` is re-created.

---

## 3. Configure & run the frontend

```dotenv
# frontend/.env
VITE_API_URL=http://localhost:8080      # or your deployed backend URL
```

```bash
cd frontend && npm ci && npm run build  # or `npm run dev` for local
```

The wallet (Phantom/Solflare/etc.) must be set to **Devnet**. Users connect, sign in
(SIWS), deposit devnet SOL, bet (signed command), and withdraw — all against the devnet
program.

---

## 4. Smoke test

```bash
# health (expects chain:true)
curl -s http://localhost:8080/health

# full on-chain flow against your devnet deployment (no DB needed):
SQLX_OFFLINE=true \
  RPC_URL=https://api.devnet.solana.com \
  PROGRAM_ID=6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp \
  OPERATOR_KEYPAIR=/absolute/path/to/devnet-operator.json \
  FEE_BPS=500 \
  cargo run --manifest-path backend/Cargo.toml --example e2e_localnet
```

The e2e example drives initialize → create_market → deposit → bet → resolve → claim →
collect_fees → withdraw plus the refund edge case, asserting the parimutuel math (and the
fee, when `FEE_BPS > 0`) at each step.

---

## 5. Rollback / teardown

- **Redeploy** older code: `solana program deploy` the previous `.so` (upgrade authority).
- **Reclaim rent**: `solana program close <PROGRAM_ID> --url devnet` (irreversible; frees
  the program-data rent back to the authority). Only do this on devnet.
