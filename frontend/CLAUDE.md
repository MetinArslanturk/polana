# frontend — agent guide

> Scoped guide for the `/frontend` app. The **root [../CLAUDE.md](../CLAUDE.md) is the source of
> truth** for product, custody/trust model, and the phased roadmap — read it first. This file
> covers only how the frontend is built and the conventions to follow when working in it.

---

## What this app is

The Polana UI. Users connect a Solana wallet, browse parimutuel markets, and act on them. It
talks **mostly to our backend** REST API — not the chain directly. The only client-side signing
is: SIWS login (message), bets/withdrawals (ed25519 **command** messages), and deposits/withdraws
(real on-chain txs). The backend operator submits all transactions. See root §4 (custody) and §7
(frontend design).

## Stack

React 19 · Vite · TypeScript · React Router v7 · TailwindCSS v4 (`@tailwindcss/vite`) · Jotai ·
**oxlint** + **oxfmt**.

Wallet + chain libs (Wallet Standard connect/sign, `@solana/kit` for any client-side RPC/encoding)
are **added per phase** — not installed yet. Use the `solana-dev` skill conventions when wiring
them (wallet-standard-first connect, `@solana/kit` for client code).

## Layout

```
frontend/
  index.html          # <title>Polana</title>, mounts #root
  vite.config.ts      # react + @tailwindcss/vite plugins; dev port 5173
  .oxlintrc.json      # lint config (react/typescript/unicorn plugins)
  src/
    main.tsx          # mounts <RouterProvider>
    router.tsx        # route table (see below)
    App.tsx           # layout shell: nav + <Outlet> + footer
    index.css         # `@import "tailwindcss"` + base dark theme
    pages/                  # MarketList, MarketDetail (+BetForm), Portfolio (+WithdrawForm), Admin
    components/WalletButton.tsx  # connect + SIWS login (header)
    components/BetForm.tsx       # place bet: prepare → sign command bytes → submit
    lib/api.ts              # typed backend REST client (VITE_API_URL); money fields are strings
    lib/format.ts           # display helpers (lamports→SOL via bigint, shortAddress)
    lib/wallet.ts           # Wallet Standard discovery + connect + signMessageBase58
    state/atoms.ts          # Jotai: connectedWallet, wallet (addr), session (persisted), balance
```

The backend base URL is `import.meta.env.VITE_API_URL` (default `http://localhost:8080`); set it
in `.env.local` (see `.env.example`). `GET /markets` returns money as **strings** — parse to
`bigint` for math, `formatSol` only for display.

### Routes (root §7)

`/` → MarketList · `/markets/:id` → MarketDetail (+ place bet) · `/portfolio` → balance/bets +
deposit/withdraw · `/admin` → admin-gated (create/lock/resolve). All nest under `App` via
`<Outlet>`.

### State (Jotai, `src/state/atoms.ts`)

`walletAtom` (pubkey | null) · `sessionAtom` (JWT | null) · `balanceAtom` (`bigint` lamports) ·
`marketsAtom` (`Market[]`). Add atoms here as flows land; keep components reading from atoms.

## Build / run / test

```bash
npm install
npm run dev            # http://localhost:5173
npm run build          # tsc -b && vite build  (must stay green)
npm run lint           # oxlint  (exit 0, no warnings)
npm run format         # oxfmt (write) ; npm run format:check to verify in CI
```

## Conventions

- **Money is integer-only** — represent token base units (lamports) as `bigint`, **never floats**
  or `number`. Format for display only at the edge.
- **Treat backend/chain data as untrusted** — validate shapes before rendering.
- **Show a clear summary before any signature** (deposit tx, withdraw, or bet command) so the user
  sees exactly what they authorize (root §7).
- Keep components minimal and **Tailwind-only** (no heavy UI kit).
- Run `oxfmt` + `oxlint` clean before every commit. oxfmt defaults: semicolons, double quotes —
  don't fight the formatter.
- Default to localnet/devnet RPC. **Never mainnet.**

## Status

**Phases 4–6 complete.** Read-only markets + SIWS login; **place-bet**/**withdraw**/**deposit**
flows + **portfolio** reads; and the **admin panel** (`Admin` page gated on `GET /me` `is_admin`):
`CreateMarketForm` + `ManageMarkets` (Lock / Resolve YES-NO via `/admin/*`). `MarketDetail` shows a
`ClaimSection` once Resolved (winner + Claim winnings → `/me/claim/:id`). Three signing shapes:
`signTextBase58` (SIWS), `signBytesBase58` (bet/withdraw commands — base58 binary),
`signTransactionBase64` (deposit). Wallet-signing flows are build-verified (need a real browser
wallet). Next: **Phase 7 — settlement & polish** (end-to-end resolved-market demo, edge-case UI).
