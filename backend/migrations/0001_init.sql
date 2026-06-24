-- Polana backend schema (Phase 2).
--
-- Money columns are integer lamports stored as BIGINT (i64). Max ~9.2e18 lamports
-- (~9.2e9 SOL) — ample. Never floats.
--
-- Column provenance (CLAUDE.md §6):
--   [CACHE] = derived mirror of on-chain state, rebuildable by the Phase 3 sync task.
--   [APP]   = source-of-truth app data that does not live on chain.

-- Users: one row per wallet that has authenticated.
CREATE TABLE users (
    wallet       TEXT PRIMARY KEY,                 -- [APP] base58 Solana pubkey
    display_name TEXT,                             -- [APP]
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Markets: on-chain Market mirror + off-chain presentation fields.
CREATE TABLE markets (
    market_id     BIGINT PRIMARY KEY,              -- [CACHE] on-chain market id
    creator       TEXT        NOT NULL,            -- [CACHE] base58 pubkey
    title         TEXT        NOT NULL,            -- [APP]
    description   TEXT,                            -- [APP]
    category      TEXT,                            -- [APP]
    image_url     TEXT,                            -- [APP]
    status        TEXT        NOT NULL DEFAULT 'Open', -- [CACHE] Open|Locked|Resolved
    yes_pool      BIGINT      NOT NULL DEFAULT 0,  -- [CACHE] lamports
    no_pool       BIGINT      NOT NULL DEFAULT 0,  -- [CACHE] lamports
    winning_side  TEXT,                            -- [CACHE] YES|NO, null until resolved
    lock_ts       BIGINT      NOT NULL,            -- [CACHE] unix seconds
    resolve_ts    BIGINT,                          -- [CACHE] unix seconds, null until resolved
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT markets_status_chk CHECK (status IN ('Open', 'Locked', 'Resolved')),
    CONSTRAINT markets_winning_side_chk CHECK (winning_side IS NULL OR winning_side IN ('YES', 'NO'))
);

-- Bets: a user's signed command + its on-chain submission lifecycle.
CREATE TABLE bets (
    id          BIGSERIAL PRIMARY KEY,
    wallet      TEXT        NOT NULL REFERENCES users (wallet),       -- [APP/CACHE]
    market_id   BIGINT      NOT NULL REFERENCES markets (market_id),  -- [CACHE]
    side        TEXT        NOT NULL,                                 -- [CACHE] YES|NO
    amount      BIGINT      NOT NULL,                                 -- [CACHE] lamports
    nonce       BIGINT      NOT NULL,                                 -- [APP] command nonce used
    command_sig TEXT,                                                 -- [APP] ed25519 command signature (base58)
    tx_sig      TEXT,                                                 -- [CACHE] on-chain tx signature
    status      TEXT        NOT NULL DEFAULT 'pending',               -- [APP] pending|confirmed|failed
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT bets_side_chk CHECK (side IN ('YES', 'NO')),
    CONSTRAINT bets_status_chk CHECK (status IN ('pending', 'confirmed', 'failed'))
);
CREATE INDEX bets_wallet_idx ON bets (wallet);
CREATE INDEX bets_market_idx ON bets (market_id);

-- Deposits: real on-chain transfers into the vault, tracked to confirmation.
CREATE TABLE deposits (
    id           BIGSERIAL PRIMARY KEY,
    wallet       TEXT        NOT NULL REFERENCES users (wallet),  -- [APP/CACHE]
    amount       BIGINT      NOT NULL,                            -- [CACHE] lamports
    tx_sig       TEXT        NOT NULL UNIQUE,                     -- [CACHE] on-chain tx signature
    status       TEXT        NOT NULL DEFAULT 'pending',          -- [APP] pending|confirmed
    confirmed_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT deposits_status_chk CHECK (status IN ('pending', 'confirmed'))
);
CREATE INDEX deposits_wallet_idx ON deposits (wallet);

-- Login nonces: short-lived, single-use challenge per wallet for SIWS.
CREATE TABLE login_nonces (
    wallet     TEXT PRIMARY KEY,                  -- [APP]
    nonce      TEXT        NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);
