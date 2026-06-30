# Polana — Minimalist Prediction Market on Solana

> **This file is the single source of truth for the project.** Every AI agent (and human)
> reads this file at the start of an iteration and updates the roadmap checkboxes + "Working
> log" at the end. Keep it accurate. If reality diverges from this doc, fix the doc.

---

## 1. What we are building

Polana is a **minimalist clone of Polymarket** running on **Solana**. It is a **training
project** — favor the simplest design that is still correct over production completeness.

Users connect a Solana wallet, browse prediction markets ("bets"), stake funds on an outcome,
and later see their bet history and winnings. Admins create and resolve markets. **The system
never supplies money** — every market is funded entirely by the players. Winners take the
losers' stake (a **parimutuel** pool, see §3).

### 1.1 Defining product decisions

| Decision | Choice | Why |
|----------|--------|-----|
| Market type | **Binary parimutuel** (YES / NO pools) | No order book / no matching engine. Simple, faithful to "winners take losers' money". |
| Custody | **Custodial / operator model** | Users deposit into a program vault. Backend operator keypair is the on-chain authority. |
| User ↔ chain | **Users never call the program directly.** They sign *commands*; the backend submits transactions. | Matches the requested UX. See §4. |
| Settlement | Manual admin resolution (no oracle) | Training scope. Oracle integration is a stretch goal. |
| Asset | **Native SOL** for v1 (lamports). USDC/SPL is a later migration. | Simplest accounting, no SPL mint/ATA/CPI setup. (Decided 2026-06-16.) |
| Cluster | **localnet (Surfpool) → devnet**. Never mainnet. | Safety. |

---

## 2. Tech stack

### Backend (`/backend`)
- **Rust** + **Tokio** (async runtime)
- **Axum** (HTTP API)
- **sqlx** (compile-time-checked queries, async)
- **PostgreSQL** (cache of confirmed chain state + non-critical app data)
- Solana access from Rust: **`anchor-client`** + **`solana-sdk`** (operator submits txs)
- Auth: **Sign-In-With-Solana (SIWS)** style signed-message login → JWT session

### Frontend (`/frontend`)
- **React** + **Vite**
- **React Router**
- **TailwindCSS**
- **Jotai** (state)
- **Oxlint** + **Oxfmt** (lint/format)
- Wallet + chain: **Solana Wallet Standard** for connect/sign; **`@solana/kit`** for any
  client-side RPC/encoding. (Frontend mostly talks to *our backend*, not the chain directly —
  it only signs deposits/withdrawals and login/command messages.)

### Program / smart contracts (`/contract`)
- **Anchor** (Rust) program(s) for Solana
- Tests: **LiteSVM** (fast, in-process) for unit tests; **Surfpool** for local integration
- Client/IDL: Anchor-generated IDL; generate a typed TS client (Codama) if/when the frontend
  needs to read chain state directly

### Tooling conventions
- Prefix Solana CLI calls with `NO_DNA=1` (non-interactive agent mode), e.g. `NO_DNA=1 anchor build`.
- **Default to localnet/devnet. Never target mainnet.** Always simulate before sending.

---

## 3. Domain model & money flow (parimutuel)

A **market** is a yes/no question (e.g. "Will SOL be > $200 on 2026-07-01?").

- Each market has two pools: `yes_pool` and `no_pool` (total staked on each side).
- A user **bet** = `{ market, side (YES/NO), amount }`. The amount is added to that side's pool
  and recorded as the user's position.
- States: `Open` (accepting bets) → `Locked` (cut-off reached, no more bets) → `Resolved`
  (admin sets the winning side).
- **Payout**: when resolved, the *entire* market pool (`yes_pool + no_pool`) is distributed to
  the winning side's bettors **pro-rata** to their stake:
  `payout_i = total_pool * (stake_i / winning_pool)`.
  Losers get nothing. Winners get their stake back **plus** a share of the losers' pool.
- Optional **protocol fee** (a few %, taken off the top before distribution). Skip in v1; design
  the field so it can be enabled later.
- Edge cases to handle explicitly:
  - No bets on the winning side → refund everyone (or void). Define and document the rule.
  - Market locked with bets only on one side → refund (no real market). Document the rule.

Amounts are integers in the token's base units (lamports for SOL, 6-decimals for USDC). **Never
use floats for money.** Use integer math + documented rounding (round down per user, dust stays
in vault).

---

## 4. Custody & trust model (the important part)

**Users do not interact with the program directly.** The flow:

1. **Connect & login** — User connects wallet, signs a SIWS message. Backend verifies the
   signature and issues a JWT session. No funds move.
2. **Deposit** — User signs a *real on-chain transaction* transferring funds into the program's
   **vault PDA**. (This is the one place a user signs an actual transfer.) Backend watches for
   confirmation, then credits the user's off-chain/on-chain balance.
3. **Place bet** — User signs an **off-chain command message** (ed25519), e.g.
   `{action:"bet", market, side, amount, nonce, expiry}`. The **backend operator** submits the
   on-chain instruction that debits the user's balance and adds to the pool. The user pays no
   gas and signs no transaction here — only the command.
4. **Resolve** — Admin/operator only. Backend submits the resolve instruction.
5. **Withdraw** — User requests withdrawal (signs a withdraw command). Backend operator submits
   the instruction releasing funds from the vault to the user's wallet.

### Trust level — **v1 targets HARDENED** (decided 2026-06-16)
- **Hardened (the v1 goal):** The program itself verifies the user's ed25519 command signature
  **on-chain** before mutating that user's balance, so the operator *cannot* move a user's funds
  without a valid signed command. Implemented via the ed25519 sig-verify instruction included in
  the same transaction (the program inspects the Instructions sysvar to confirm a matching
  verified `{user, action, market, side, amount, nonce, expiry}` message). The program stores a
  per-user `nonce` to prevent replay; commands carry an `expiry`.
- **Baseline (off-chain only):** Backend verifies the command signature in the API and acts as
  sole on-chain authority. We do this verification *too* (fail fast / good UX), but it is **not**
  sufficient on its own for v1 — the on-chain check is the real guarantee.

> Build instructions so the on-chain sig-verify check is present from the start. The operator
> still pays gas and submits the tx; the user's signature is what authorizes the balance change.
> Always document which level the code currently implements.

---

## 5. On-chain program design (Anchor)

Keep accounts minimal. Suggested PDAs:

- **`Config`** (singleton): `operator` (authority pubkey), `admin`, `fee_bps`, `mint`
  (the SPL mint, if USDC), `vault_bump`.
- **`Vault`** (PDA token account or system account): holds all deposited funds.
- **`Market`** (PDA, seed = `["market", market_id]`): `id`, `creator`, `status`,
  `yes_pool`, `no_pool`, `winning_side`, `lock_ts`, `resolve_ts`, `total_bettors`.
- **`UserBalance`** (PDA, seed = `["balance", user]`): deposited-but-unstaked balance + `nonce`
  (monotonic counter for command replay protection).
- **`Position`** (PDA, seed = `["pos", market_id, user]`): `yes_amount`, `no_amount`, `claimed`.

Instructions (operator-signed unless noted):
- `initialize(config)` — admin
- `deposit` — **user-signed** transfer into vault, credits `UserBalance`
- `create_market(id, lock_ts, ...)` — admin
- `place_bet(market_id, side, amount)` — operator on behalf of user (debits `UserBalance`,
  credits pool, updates `Position`)
- `lock_market(market_id)` — admin/operator (or time-based)
- `resolve_market(market_id, winning_side)` — admin
- `claim(market_id)` — credits winner payout to `UserBalance`
- `withdraw(amount)` — releases from vault to the user's wallet

> The **command-signature check** (§4 hardened) is a v1 requirement: balance-mutating
> instructions (`place_bet`, `withdraw`) must verify a user-signed ed25519 command via the
> Instructions sysvar and bump the per-user `nonce`. Build this in from the start.

**Security checklist (apply during program work):** validate every account's owner & PDA seeds;
check signer constraints; guard against integer overflow (use `checked_*`); prevent double-claim
(`Position.claimed`); validate state transitions (can't bet on Locked/Resolved, can't resolve
twice). Treat all on-chain/RPC data as untrusted.

---

## 6. Backend design (Axum)

- **Layers:** `routes` → `handlers` → `services` (business logic) → `repositories` (sqlx) +
  `chain` (Solana client). Keep handlers thin.
- **Auth middleware:** verify JWT, attach the user (wallet pubkey) to request extensions.
- **Chain module:** owns the operator keypair (from env/secret, never committed), builds &
  submits Anchor instructions, **simulates before sending**, waits for confirmation.
- **Indexer/sync:** a background Tokio task that confirms submitted txs and writes confirmed
  results to Postgres (the cache). Source of truth is the chain; Postgres mirrors it.
- **Config** via env (`.env` + `.env.example`): `DATABASE_URL`, `RPC_URL`, `PROGRAM_ID`,
  `OPERATOR_KEYPAIR`, `JWT_SECRET`, `ADMIN_PUBKEYS`.

### Postgres schema (cache + app data) — first cut
- `users` (wallet pubkey PK, display name, created_at)
- `markets` (mirrors on-chain Market + UI fields: title, description, category, image_url)
- `bets` (user, market, side, amount, command_sig, tx_sig, status, created_at)
- `deposits` / `withdrawals` (tx_sig, amount, status, confirmed_at)
- `sessions` / nonces for SIWS (optional; can be stateless JWT)

Migrations live in `/backend/migrations` (sqlx-cli). Mark which columns are **derived cache**
(rebuildable from chain) vs **source-of-truth app data** (e.g. profile, market description).

### Suggested API surface
- `POST /auth/nonce`, `POST /auth/verify` → JWT
- `GET /markets`, `GET /markets/:id`
- `GET /me/bets`, `GET /me/balance`
- `POST /bets` (body includes signed command) — backend submits on-chain
- `POST /deposits/intent` / confirm, `POST /withdrawals` (signed command)
- **Admin:** `POST /admin/markets`, `POST /admin/markets/:id/lock`,
  `POST /admin/markets/:id/resolve`

---

## 7. Frontend design

- **Routes:** `/` (market list), `/markets/:id` (detail + place bet), `/portfolio` (my bets +
  balance + deposit/withdraw), `/admin` (gated to admin wallets).
- **Wallet:** Wallet Standard connect button; SIWS login on connect.
- **State (Jotai):** `walletAtom`, `sessionAtom` (JWT), `marketsAtom`, `balanceAtom`.
- **Signing:** deposits/withdrawals → sign tx; bets → sign command message. Show a clear summary
  before any signature.
- **Data:** fetch from our backend REST API. Read chain directly only where it adds value.
- Keep components minimal and Tailwind-only (no heavy UI kit). `oxlint` + `oxfmt` clean before
  every commit.

---

## 8. Repository layout

```
/                  CLAUDE.md (this file), top-level README, .gitignore
/contract          Anchor workspace (programs/, tests/, Anchor.toml)
/backend           Rust/Axum/sqlx service (src/, migrations/, .env.example)
/frontend          React/Vite app (src/, index.html, tailwind config)
```

Each folder gets its own README describing how to build/run/test it.

---

## 9. Roadmap / phases

> Work top-to-bottom. Each phase ends with: it builds, its tests pass, and the checkbox +
> Working log are updated. Don't start a phase before the previous one is green unless noted.

### Phase 0 — Scaffolding & tooling
- [x] Initialize git repo, root `.gitignore`, root `README.md`
- [x] `/contract`: `anchor init`, pick program id, `anchor build` green
- [x] `/backend`: `cargo` project, Axum "hello", `.env.example`, `cargo check` green
- [x] `/frontend`: `npm create vite`, Tailwind + React Router + Jotai wired, oxlint/oxfmt configured
- [x] Document local dev (Postgres, Surfpool/validator) in each README
- [x] Decide asset for v1 (SOL vs USDC) and record it here

### Phase 1 — Program core
- [x] `Config`, `Market`, `UserBalance`, `Position`, `Vault` accounts
      (Vault = system-owned PDA holding lamports only; the other four are data PDAs)
- [x] `initialize`, `create_market`, `deposit`, `place_bet`
- [x] `lock_market`, `resolve_market`, `claim`, `withdraw`
- [x] **On-chain ed25519 command verification** for `place_bet`/`withdraw` (Instructions sysvar
      check + per-user `nonce` replay protection + command `expiry`) — see §4 hardened
- [x] Parimutuel payout math (integer, overflow-checked) + edge cases (§3)
- [x] LiteSVM unit tests for happy path + each guard (incl. bad/replayed/expired command rejected)
- [x] IDL generated and committed (`contract/idl/polana.json` + `polana.ts`)

### Phase 2 — Backend foundations
- [x] Axum app skeleton, layered structure, error handling, config loader
- [x] Postgres + sqlx, migrations, `users`/`markets`/`bets`/`deposits` tables (+ `login_nonces`)
- [x] SIWS auth: nonce → verify signature → JWT; auth middleware (`AuthUser` extractor)
- [x] Health + read endpoints (`GET /markets`, `GET /markets/:id`) from DB

### Phase 3 — Backend ↔ chain
- [x] Chain module: operator keypair, build/simulate/send Anchor ix, confirm
- [x] Background sync task: confirm txs → write cache to Postgres
- [x] Command verification: off-chain pre-check **and** attach the ed25519 sig-verify instruction
      to the tx so the program's on-chain check passes (track/serve the per-user `nonce`)
- [x] Wire `deposit`, `place_bet`, `withdraw`, admin `create/lock/resolve` end-to-end on localnet
      (proven by `backend/examples/e2e_localnet.rs` against a deployed program)

### Phase 4 — Frontend foundations
- [x] Layout, routing, Tailwind theme, Jotai atoms
- [x] Wallet connect + SIWS login against backend
- [x] Market list + market detail (read-only)

### Phase 5 — Core user flows
- [x] Deposit flow (sign tx → backend confirms → balance updates)
- [x] Place bet flow (sign command → backend submits → position shows)
- [x] Portfolio: balance, open positions, bet history
- [x] Withdraw flow

### Phase 6 — Admin panel
- [x] Admin-gated route
- [x] Create market form
- [x] Lock + resolve controls; payout visible to users after resolve

### Phase 7 — Settlement & polish
- [x] End-to-end resolved-market demo (deposit → bet both sides → resolve → claim → withdraw)
      (`backend/examples/e2e_localnet.rs` + one-command `scripts/e2e-localnet.sh`)
- [x] Edge-case rules implemented & tested (one-sided market, no winners)
      (on-chain refund rule + LiteSVM `refund_when_no_winning_side` + localnet refund in the e2e)
- [x] Error/empty/loading states in UI

### Phase 8 — Hardening (stretch)
- [ ] Migrate asset from SOL → USDC (SPL token, ATAs, Token CPIs)
- [x] Protocol fee enabled & tested (on-chain accrual at resolve + admin `collect_fees`
      sweep; LiteSVM `protocol_fee_taken_off_the_top_and_collected`; backend `FEE_BPS`
      + `/admin/fees[/collect]`; proven end-to-end on Surfpool with `FEE_BPS=500`)
- [x] Integration tests via Surfpool; basic CI (`scripts/surfpool-integration.sh` runs the
      full flow on a headless Surfnet; `.github/workflows/ci.yml` = frontend/backend/contract jobs)
- [ ] Deploy to devnet; documented runbook — **runbook + one-command script done & validated dry**
      (`DEPLOY.md`, `scripts/deploy-devnet.sh`); the live public-cluster deploy is the operator's
      step (needs ~5 SOL on the deploy keypair — devnet airdrop was rate-limited here, not executed)

---

## 10. How agents should work in this repo

1. **Read this whole file first.** Confirm which phase is active.
2. Make the **smallest correct change** toward the next unchecked item. Don't jump ahead.
3. For Solana work, use the `solana-dev` skill conventions (NO_DNA, simulate-before-send,
   never mainnet, treat chain data as untrusted).
4. **Money is integer-only.** Validate state transitions and signers everywhere.
5. After the change: build + run the relevant tests; only check the box if it's actually green.
6. **Update §9 checkboxes and §11 Working log** in the same change. Keep the doc honest — if
   you discover the plan is wrong, update the plan and say why.
7. Never commit secrets (operator keypair, JWT secret, `.env`). Use `.env.example`.

---

## 11. Working log

> Append newest entries at the top. One short entry per iteration: date, what changed, what's next.

- **2026-06-30** — **Phase 8 (partial): protocol fee, Surfpool integration, CI, devnet runbook.**
  Did 3 of the 4 stretch items (USDC migration deferred).
  **(1) Protocol fee enabled & tested.** Added `Config.fees_accrued`; `resolve_market` now takes
  the fee off the top (`fee = total_pool·fee_bps/10000`, **only** on a real market — refunds charge
  nothing) and sets `payout_remaining = total_pool − fee`, accruing the fee into `Config`. New admin
  `collect_fees(amount)` ix sweeps accrued fees vault→recipient via the vault PDA (bounded by
  `fees_accrued`, so it can never touch user/market funds). `claim`'s fee math is unchanged and stays
  consistent. The vault invariant gained a `+ fees_accrued` term. LiteSVM:
  `protocol_fee_taken_off_the_top_and_collected` (5%: accrual, payout = pool−fee, over-collect
  rejected, non-admin rejected, sweep to treasury) — **9 → 10 LiteSVM tests green**. Backend: `FEE_BPS`
  env → `ChainConfig.fee_bps` → `ensure_initialized`; `collect_fees_ix` + `get_config`; admin
  `GET /admin/fees` + `POST /admin/fees/collect`. e2e example is now fee-aware (computes expected
  payout from on-chain `fee_bps`, exercises `collect_fees`). IDL regenerated (`idl/polana.{json,ts}`).
  **(2) Surfpool integration + CI.** `scripts/surfpool-integration.sh` boots a headless offline
  Surfnet, deploys, funds an operator, and runs the full flow with `FEE_BPS=500` — **ran green**
  (0.15 SOL fee accrued + collected). `.github/workflows/ci.yml`: frontend (oxlint/oxfmt/build),
  backend (`SQLX_OFFLINE` check + clippy `-D warnings` + test), contract (install Solana+Anchor →
  `anchor build` → LiteSVM tests). Dropped `cargo fmt --check` from backend CI (pre-existing code
  isn't rustfmt-default-clean; out of scope to reformat). Frontend/backend job commands verified
  locally; YAML validated.
  **(3) Devnet deploy.** `scripts/deploy-devnet.sh` (build → mainnet-guard → declare_id↔keypair check
  → balance/airdrop → deploy/upgrade) + `DEPLOY.md` runbook (program + backend + frontend + fee ops +
  smoke test + rollback). The **live deploy was not executed** — the deploy keypair has 1 SOL on
  devnet and a fresh deploy needs ~5 SOL; devnet airdrop was rate-limited. Note in DEPLOY.md: the new
  `fees_accrued` field means an old `Config` can't deserialize → use a fresh program id on devnet.
  Next: remaining Phase 8 — **USDC migration** + the live devnet deploy when the keypair is funded.
- **2026-06-26** — **Fix: signed commands are now human-readable UTF-8 text (wallet compat).**
  Wallets refuse `signMessage` on raw binary / transaction-looking payloads ("You cannot sign
  solana transactions using sign message"), which broke the bet/withdraw flows (SIWS worked
  because it's text). Reworked `polana::command::build_command_message` from a packed binary blob
  to a readable multi-line string (`POLANA_CMD_V1\naction: …\nuser: <base58>\nmarket: …\nside: …`),
  and `COMMAND_DOMAIN` to `&str`. Both signer and verifier call the same fn so the on-chain ed25519
  check is unchanged — and the user can now read what they authorize. 10 LiteSVM tests still green;
  program rebuilt + redeployed to localnet; backend rebuilt (path dep). **Backend must be restarted
  to pick up the new format; the program must be redeployed.** No frontend change (it signs whatever
  bytes the backend returns). Next: **Phase 8 — hardening (stretch)**.
- **2026-06-26** — **Phase 7 step 2 — UI state polish → Phase 7 complete.** Extracted shared
  `components/ui.tsx` (`Loading`/`Empty`/`ErrorBox`) and standardized the read pages
  (`MarketList`/`MarketDetail`/`Portfolio`) on them for consistent loading/empty/error rendering.
  `api.ts` now turns fetch network failures into a friendly "Cannot reach the backend at <url> —
  is it running?" (verified live). All pages already had loading/empty/error + per-form
  busy/error/success states; this unifies them. `build`/`lint`/`format` green. **Phase 7 complete.**
  Remaining: **Phase 8 — hardening (stretch)** (USDC, protocol fee, Surfpool/CI, devnet).
- **2026-06-26** — **Phase 7 step 1 — settlement demo + edge cases on localnet.** Extended
  `backend/examples/e2e_localnet.rs` with a second scenario proving the **refund edge case**: a
  one-sided market (only YES staked) resolved to the empty NO side refunds every bettor their own
  stake — `carol` deposits 2 SOL, bets YES, market resolves NO, claims, balance back to 2 SOL.
  Added `scripts/e2e-localnet.sh` (one command: start validator → deploy → fund operator → run the
  full deposit→bet→resolve→claim→withdraw + refund flow). Ran it green against `solana-test-validator`
  (4.0.0). So the settlement demo and the §3 edge rule are both verified end-to-end on a real
  validator (the LiteSVM `refund_when_no_winning_side` test covers it at the program level too).
  Next step: UI error/empty/loading polish.
- **2026-06-26** — **Phase 6 step 2 — lock/resolve controls + user claim → Phase 6 complete.**
  Admin `ManageMarkets` lists all markets with status-aware controls — **Lock** (Open),
  **Resolve YES/NO** (Locked), and the winner+pool readout (Resolved) — each calling the
  `/admin/*` endpoints and refetching. `MarketDetail` now branches on status: bet form (Open),
  locked notice (Locked), and a **`ClaimSection`** (Resolved) showing the winning side and a
  **Claim winnings** button (`POST /me/claim/:id`) — payout is visible to users after resolve.
  Verified live (preview): a seeded resolved market shows "winner YES", pools, and the claim CTA.
  `build`/`lint`/`format` green. **Phase 6 complete.** Next: **Phase 7 — settlement & polish**.
- **2026-06-26** — **Phase 6 step 1 — admin-gated route + create-market form.** `Admin` page
  fetches `GET /me` with the session JWT and gates on `is_admin` (shows connect/not-admin/checking
  states). `CreateMarketForm` collects market id, title, description, and a `datetime-local` lock
  time (→ unix seconds, validated future) and calls `POST /admin/markets`. Added admin API helpers
  (`adminCreateMarket`/`adminLockMarket`/`adminResolveMarket`/`claimMarket`). Verified live
  (preview): the admin gate renders. `build`/`lint`/`format` green. Next step: lock/resolve controls
  + user claim after resolve.
- **2026-06-26** — **Phase 5 step 3 — deposit flow → Phase 5 complete.** Deposit is user-signed
  (§4) but the wallet needs no cluster/RPC knowledge: backend `POST /deposits/prepare` builds the
  **unsigned** deposit tx (user = fee payer + recent blockhash, bincode+base64), the wallet **signs**
  it (`solana:signTransaction` feature → `signTransactionBase64`), and `POST /deposits/submit`
  **submits** it to the operator's RPC and confirms. Added `chain::build_unsigned_deposit_tx` +
  `submit_signed_tx` (deps `bincode`/`base64`), the `deposits` route, and a `DepositForm` on the
  portfolio. After confirmation `/me/balance` (read from chain) reflects the credit. Build/lint/
  format green; wallet-signing is build-verified (needs a real browser wallet). **Phase 5 complete.**
  Next: **Phase 6 — Admin panel**.
- **2026-06-26** — **Phase 5 step 2 — frontend bet + withdraw flows + portfolio.** Refactored
  `lib/wallet.ts` to sign raw bytes (`signMessage(Uint8Array)`) with helpers `signTextBase58` (SIWS)
  and `signBytesBase58` (commands are base58 binary, not text). `BetForm` (on `MarketDetail`, Open
  only): amount in SOL → `/bets/prepare` → sign the canonical command bytes → `/bets`; refetches the
  market on success. `Portfolio`: balance + open positions + bet history (`/me/balance|positions|
  bets`) with a `WithdrawForm` (`/withdrawals/prepare`→sign→`/withdrawals`). `solToLamports` parser
  (decimal SOL → lamports, bigint, ≤9 dp). Verified live (preview): market detail shows pools +
  "connect to bet" gate, portfolio shows the sign-in gate; the wallet-signing happy-path is
  build-verified (reuses SIWS signMessage + the Phase-3-proven command endpoints). `build`/`lint`/
  `format` green. Next step: deposit flow (user-signed tx).
- **2026-06-26** — **Phase 5 step 1 — backend portfolio read endpoints.** Auth-gated `GET /me/balance`
  (on-chain `UserBalance.balance`, "0" if none), `GET /me/positions` (the caller's on-chain
  positions across known markets, yes/no amounts as strings), and `GET /me/bets` (history from the
  `bets` cache table). Added `repo::list_user_bets` + `Bet`/`BetDto` models; regenerated `.sqlx`.
  Verified live: SIWS login → `/me/bets` → `200 []`; `/me/balance` → `503` when chain unconfigured.
  Build offline, clippy clean, tests green. Next: the frontend deposit/bet/withdraw flows + portfolio.
- **2026-06-26** — **Phase 4 step 2 — wallet connect + SIWS login → Phase 4 complete.** Added the
  Solana Wallet Standard integration (`src/lib/wallet.ts`: `getWallets` discovery filtered to
  `standard:connect` + `solana:signMessage`; `connectWallet` returns a handle whose
  `signMessageBase58` signs UTF-8 message bytes and base58-encodes the sig). `WalletButton`
  component runs the full SIWS flow — connect → `/auth/nonce` → sign the returned message →
  `/auth/verify` → store the JWT in `sessionAtom` (persisted via `atomWithStorage`, survives
  reloads); shows the connected address + Disconnect, a multi-wallet picker, and graceful
  errors/no-wallet. Atoms: `connectedWalletAtom` (live handle) + persisted `sessionAtom`. Verified
  live (preview): button renders, no-wallet path shows the install hint, error states render; the
  signing happy-path needs a real browser wallet (the backend SIWS endpoints were proven
  end-to-end in Phase 2). `build`/`lint`/`format` green. Next: **Phase 5 — core user flows**.
- **2026-06-26** — **Phase 4 step 1 — read-only market UI wired to the backend.** Added a typed
  API client (`src/lib/api.ts`, base `VITE_API_URL` → default `http://localhost:8080`; money fields
  are strings) + display helpers (`src/lib/format.ts`, lamports→SOL via `bigint`, never floats).
  `MarketList` and `MarketDetail` now fetch from `GET /markets` / `GET /markets/:id` with
  loading/error/empty states; the list shows YES/NO implied % and pool size, the detail shows both
  pools + winner. Verified live (preview screenshot): with the backend serving a seeded 2/1 SOL
  market the UI renders "YES 66% / NO 34% · Pool 3 SOL". `build`/`lint`/`format` green. Added
  `.claude/launch.json` (preview) + `frontend/.env.example`. Next step: wallet connect + SIWS login.
- **2026-06-26** — **Phase 3 step 4 — localnet end-to-end → Phase 3 complete.** Split the backend
  into a **lib + thin bin** (`src/lib.rs` `run()`) so an example can reuse the chain layer. Added
  `ChainClient` helpers `deposit_ix` (user-signed), `send_user_signed`, `airdrop`,
  `get_user_balance`/`get_position`. New `backend/examples/e2e_localnet.rs` drives the whole flow
  against a deployed program: initialize → create_market → **user-signed deposit** → **signed-command
  place_bet** (operator-submitted, on-chain ed25519 verify) → lock → resolve → **claim** (winner
  takes the 3 SOL pool, position closed; loser claim rejected) → **withdraw**. Verified on
  `solana-test-validator` (Solana 4.0.0): deployed the program (id matches `declare_id!`), funded an
  operator, `cargo run --example e2e_localnet` → all asserts pass. Also booted the backend with chain
  env: RPC connected, `Config` already-initialized (idempotent), sync task running, `/health` →
  `chain:true`. Lib `pub` items make the builders first-class API (no `dead_code` allows). Next:
  **Phase 4 — Frontend foundations**.
  Run e2e: start `solana-test-validator`, `solana program deploy --program-id
  contract/target/deploy/polana-keypair.json contract/target/deploy/polana.so`, then
  `SQLX_OFFLINE=true RPC_URL=… PROGRAM_ID=… OPERATOR_KEYPAIR=… cargo run --example e2e_localnet`.
- **2026-06-26** — **Phase 3 step 3 — background sync task.** `sync.rs`: a Tokio task (spawned at
  startup when chain is configured, 5s interval) that mirrors confirmed on-chain market state into
  the Postgres cache — for each known `market_id` it fetches the on-chain `Market` and overwrites
  the derived-cache columns (`status`, `yes_pool`, `no_pool`, `winning_side`, `resolve_ts`) while
  leaving app-data columns (title/description/…) untouched. Added `chain::get_market` +
  `repo::list_market_ids`/`update_market_cache`; regenerated `.sqlx`. So `GET /markets` reflects
  pools/status after bets and resolution without manual writes. Build offline, clippy clean, tests
  green. Remaining Phase 3: deposit (user-signed) + the localnet end-to-end run.
- **2026-06-26** — **Phase 3 step 2 — operator write path + command endpoints.** Chain module
  now builds every instruction by reusing the `polana` crate types (`instruction::*`/`accounts::*`
  + `command::build_command_message`), and `submit()` **simulates then send-and-confirms**
  operator-signed txs (aborts on sim failure). Account reader `get_user_nonce` + `ensure_initialized`
  (auto-creates `Config` on first startup, operator = on-chain admin). New write endpoints:
  admin `POST /admin/markets` + `/admin/markets/:id/lock` + `/admin/markets/:id/resolve`
  (gated by `ADMIN_PUBKEYS`); the hardened command flow `POST /bets/prepare`→`/bets` and
  `POST /withdrawals/prepare`→`/withdrawals` (prepare serves the on-chain nonce + canonical message;
  submit re-verifies the ed25519 sig **off-chain**, then attaches the sig-verify ix so the program's
  **on-chain** check passes); and `POST /me/claim/:market_id`. Money crosses the wire as strings.
  `AppError` gained `Forbidden`/`ServiceUnavailable`; chain runs read-only if unconfigured. 4 unit
  tests (auth + ed25519 ix layout + PDA determinism); build offline, clippy clean. Deposit (user-
  signed) + the localnet end-to-end run + the sync task are the remaining Phase 3 steps.
- **2026-06-26** — **Phase 3 step 1 — chain module scaffolding.** Added the Solana operator layer
  to the backend: deps `anchor-client` 1.1 (`async`) + `anchor-lang` 1.0 + a **path dependency on
  the `polana` program crate** (so the backend reuses the exact instruction/account/command types
  — no re-deriving discriminators) + split crates `solana-rpc-client`/`solana-keypair`. Dependency
  versions align on `solana-pubkey ^3` (anchor-lang and the RPC client share the same `Pubkey`
  type). `chain.rs`: `ChainClient` loads the operator keypair, parses the program id, opens a
  nonblocking `RpcClient` (confirmed), and exposes a startup `health_check` (RPC `get_version`).
  `AppState.chain: Option<ChainClient>` — present only when `RPC_URL`/`PROGRAM_ID`/
  `OPERATOR_KEYPAIR` are all set; otherwise the API runs read-only (and `GET /health` reports
  `chain: false`). Builds offline (`.sqlx` cache), clippy clean, tests green. Next step:
  instruction builders + simulate/send/confirm.
- **2026-06-24** — **Phase 2 — Backend foundations complete.** Layered Axum app over Postgres 16.
  `config` (requires `DATABASE_URL`/`JWT_SECRET`), JSON `AppError`, `AppState` (pool + jwt secret +
  admin set), `db` (pool + `sqlx::migrate!` at startup). Migration `0001_init.sql`:
  `users`/`markets`/`bets`/`deposits`/`login_nonces` (money = `BIGINT` lamports; cache vs app-data
  columns marked). **sqlx is compile-time-checked** with a committed `.sqlx/` offline cache, so the
  crate builds with no DB (verified `SQLX_OFFLINE=true`). **SIWS→JWT auth** (`auth.rs`):
  `/auth/nonce` issues a single-use 5-min nonce + the exact message to sign; `/auth/verify` checks
  the ed25519 sig (`ed25519-dalek` `verify_strict`), upserts the user, issues an HS256 JWT (24h);
  `AuthUser` extractor guards `GET /me`. Read endpoints `GET /markets`, `GET /markets/:id` from the
  cache (amounts serialized as strings). 2 unit tests (SIWS/JWT) green; full flow verified
  end-to-end vs Postgres (nonce→sign→verify→/me, replay rejected, 404/401 paths). Clippy clean.
  Local dev DB via Docker `polana-pg`. Note: this SIWS login is distinct from the on-chain
  **command** signatures (Phase 3). Next: **Phase 3 — Backend ↔ chain**.
- **2026-06-24** — **Claim refinement: close-on-settle + liability tracking.** `claim` now closes
  the `Position` on success (`close = operator`, refunding the bet-time rent — recovers per-position
  rent at scale) instead of a `claimed` flag; double-claim is prevented by the account no longer
  existing. Added `Market.payout_remaining` (set to the full pool at resolve, drawn down per claim)
  so the vault invariant is self-auditable: `vault == Σ user_balances + Σ unresolved pools +
  Σ resolved payout_remaining`. New `NothingToClaim` guard rejects zero-payout (loser) claims —
  loser positions are left as-is (their rent stays locked; acceptable for v1, sweep is a later
  option). Removed the now-unused `Position.claimed` and `AlreadyClaimed`. New `vault_invariant_*`
  test asserts the invariant at every lifecycle stage; 10 LiteSVM tests green. IDL refreshed. The
  intended UX (settle lazily / fold claim into the user's own withdraw flow) is a **Phase 3**
  backend concern. Next: **Phase 2 — Backend foundations**.
- **2026-06-24** — **Phase 1 — Program core complete.** Implemented the full Anchor program:
  accounts `Config`/`Market`/`UserBalance`/`Position` (data PDAs) + a system-owned `Vault` PDA
  (lamports only; deposits CPI-transfer in, withdraws sign out via `invoke_signed`). All 8
  instructions (`initialize`/`create_market`/`deposit`/`place_bet`/`lock_market`/`resolve_market`/
  `claim`/`withdraw`). **Hardened ed25519 command verification** (`src/command.rs`): handlers
  rebuild the canonical signed message and confirm a matching self-contained ed25519 sig-verify ix
  sits immediately before them via the Instructions sysvar (`get_instruction_relative(-1)`), plus
  per-user `nonce` (replay) + `expiry` checks. Parimutuel payout in `u128` with `checked_*`; refund
  rule = if the winning side has zero stake, everyone is refunded their own stake (covers one-sided
  / no-winner markets). 8 LiteSVM tests green (happy path incl. claim+withdraw, refund edge,
  tampered/missing/replayed/expired command, unauthorized operator, bet-when-locked). IDL committed
  to `contract/idl/`. Deps: enabled anchor `init-if-needed`, added `solana-instructions-sysvar`,
  litesvm `precompiles` feature (for the native ed25519 program in tests). Next: **Phase 2 —
  Backend foundations** (sqlx migrations, SIWS+JWT, read endpoints).
- **2026-06-21** — `/contract` scaffold + local-dev docs → **Phase 0 complete**. `anchor init`
  (program **polana**, id `6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp`, modular `src/`:
  `constants`/`error`/`instructions`/`state`) with Anchor 1.0.1 / Solana 4.0.0. `anchor build`
  green; LiteSVM `test_initialize` passes (`cargo test`). Documented local dev in all three READMEs
  (backend: Postgres via Docker; contract: Anchor/Surfpool + `anchor keys sync`; frontend: Node +
  backend API). Asset-for-v1 box checked (native SOL, already recorded §1.1/§12). Added
  `contract/CLAUDE.md`. Next: **Phase 1 — Program core** (accounts, instructions, on-chain ed25519
  command verification, parimutuel payout math + edge cases, LiteSVM guard tests, commit IDL).
- **2026-06-21** — Git + `/frontend` (Phase 0). `git init` on branch `main` + root `.gitignore`
  (ignores `target/`, `node_modules/`, `dist/`, `.env*`, `*.keypair.json`, Anchor/editor/OS junk);
  root `README.md` already present. Scaffolded `/frontend` via Vite (React 19 + TypeScript):
  React Router v7 routes (`/`, `/markets/:id`, `/portfolio`, `/admin`) under an `App` layout shell,
  TailwindCSS v4 (`@tailwindcss/vite`), Jotai atoms (`wallet`/`session`/`balance`/`markets`, money
  as `bigint` lamports), and placeholder pages. Swapped ESLint → **oxlint** + **oxfmt** (`lint`/
  `format` scripts + `.oxlintrc.json`). `build`, `lint`, `format` all green; dev server serves 200.
  Added `frontend/CLAUDE.md` (scoped agent guide). Next remaining Phase 0: `anchor init`
  (`/contract`) + per-README local-dev docs (Postgres/Surfpool).
- **2026-06-21** — Bootstrapped `/backend` (Phase 0). Cargo crate `polana-backend` (edition 2021):
  Axum 0.7 server with `config` (env loader via `dotenvy`; chain/db/auth fields stubbed `Option`
  until their phase), `error` (`AppError` → JSON), and `routes/health` (`GET /` + `GET /health`).
  Added `.env.example` + `.gitignore` (secrets excluded). `cargo check` green and warning-free;
  server boots and serves both endpoints. Added `backend/CLAUDE.md` (scoped agent guide). Next:
  remaining Phase 0 items (git init + root `.gitignore`, `anchor init`, Vite frontend), then
  Phase 2 backend foundations (sqlx migrations, SIWS+JWT, read endpoints).
- **2026-06-16** — Project planning. Created CLAUDE.md (architecture, custody model, parimutuel
  design, roadmap) and the `backend`/`frontend`/`contract` folder skeleton + READMEs. Locked two
  decisions: **v1 asset = native SOL**; **trust level = hardened (on-chain ed25519 command
  verification with per-user nonce)** — promoted into Phase 1/3 (no longer a stretch goal). Next:
  Phase 0 scaffolding (git init, anchor init, cargo + vite projects).

---

## 12. Open questions / decisions to revisit

- ~~v1 asset~~ → **Decided: native SOL** (USDC migration is Phase 8).
- ~~Trust level~~ → **Decided: hardened on-chain ed25519 verification** (Phase 1/3).
- ~~Lock mechanism: time-based auto-lock vs admin manual lock?~~ → **Both (Phase 1):** admin
  `lock_market` flips Open→Locked; `place_bet` also rejects once `now >= lock_ts`.
- ~~Refund rules for degenerate markets (one-sided / no winners)~~ → **Decided & implemented:**
  if the winning side's pool is 0 at resolve, every bettor is refunded their own total stake
  (yes+no). Bettors with stake only on the losing side of a normal market get 0.
- ~~Do we need on-chain `Position` per user?~~ → **Yes:** on-chain `Position` (PDA) is the source
  of truth for claims, with a `claimed` flag preventing double-claim.
