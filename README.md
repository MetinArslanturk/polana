# Polana

A minimalist, custodial Polymarket-style **prediction market on Solana**. Training project.

Binary parimutuel markets (YES/NO pools, winners take the losers' stake). Users connect a wallet,
deposit funds, and sign *commands* — the backend operator submits all on-chain transactions.

- `contract/` — Anchor program (on-chain logic, vault, parimutuel payout)
- `backend/` — Rust + Tokio + Axum + sqlx + PostgreSQL (API, auth, chain operator, cache)
- `frontend/` — React + Vite + React Router + Tailwind + Jotai (UI, wallet, admin panel)

> **See [CLAUDE.md](CLAUDE.md) for the full architecture, custody/trust model, and the phased
> roadmap.** That file is the source of truth and is updated every iteration.

Cluster: localnet → devnet. **Never mainnet.**
