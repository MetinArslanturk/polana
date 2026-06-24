# frontend — React / Vite

Polana's UI. Connects a Solana wallet, browses markets, signs deposits/commands, and shows the
portfolio + admin panel. Talks mostly to **our backend** REST API; signs on-chain txs only for
deposits/withdrawals and signs command messages for bets. See [../CLAUDE.md](../CLAUDE.md) §7.

Stack: React 19 · Vite · React Router v7 · TailwindCSS v4 (`@tailwindcss/vite`) · Jotai ·
TypeScript · **oxlint** + **oxfmt**.

## Status
Phase 0 — initialized. Routing, Tailwind, Jotai atoms, and four placeholder pages
(`/`, `/markets/:id`, `/portfolio`, `/admin`) are wired. `build`, `lint`, and `format` are green.
Wallet connect/SIWS and real data land in Phases 4–6.

## Prerequisites (local dev)
- **Node 20+** and npm. No other services needed for Phase 0.
- From Phase 4, the app reads our **backend** REST API (default `http://localhost:8080`) and uses
  a Solana wallet (Wallet Standard) on localnet/devnet — **never mainnet**.

## Run
```bash
npm install
npm run dev            # http://localhost:5173
npm run build          # tsc -b && vite build
npm run lint           # oxlint
npm run format         # oxfmt (write); `npm run format:check` to verify
```

## Layout
```
src/
  main.tsx        # mounts <RouterProvider>
  router.tsx      # route table (CLAUDE.md §7)
  App.tsx         # layout shell: nav + <Outlet> + footer
  index.css       # Tailwind entry + base theme
  pages/          # MarketList, MarketDetail, Portfolio, Admin
  state/atoms.ts  # Jotai: wallet, session, balance, markets
```

Money values are integer base units (lamports) — represented as `bigint`, **never floats**.
