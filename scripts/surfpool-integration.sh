#!/usr/bin/env bash
# Phase 8 integration test via Surfpool (CLAUDE.md §9 / §2).
#
# Spins up a headless, offline Surfnet, deploys the program, funds an operator,
# and runs the full backend chain flow against it — with a non-zero protocol fee
# (FEE_BPS) so the fee accrual + collect_fees path is exercised end-to-end on a
# real validator (not just LiteSVM). Reuses backend/examples/e2e_localnet.rs.
#
# Prereqs: `anchor build` in /contract (produces target/deploy/polana.{so,-keypair.json}),
# plus `surfpool`, `solana`, and `cargo` on PATH.
#
# Usage:  scripts/surfpool-integration.sh            # default FEE_BPS=500 (5%)
#         FEE_BPS=0 scripts/surfpool-integration.sh  # fee disabled
set -euo pipefail

RPC="${RPC_URL:-http://127.0.0.1:8899}"
PORT="${PORT:-8899}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OPERATOR_KEYPAIR="${OPERATOR_KEYPAIR:-/tmp/polana-operator.json}"
PROGRAM_ID="6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp"
FEE_BPS="${FEE_BPS:-500}"
SO="$ROOT/contract/target/deploy/polana.so"
PROGRAM_KP="$ROOT/contract/target/deploy/polana-keypair.json"
LOG="/tmp/polana-surfpool.log"

[ -f "$SO" ] || { echo "missing $SO — run 'anchor build' in /contract first"; exit 1; }

SURFPOOL_PID=""
cleanup() { [ -n "$SURFPOOL_PID" ] && kill "$SURFPOOL_PID" 2>/dev/null || true; }
trap cleanup EXIT

if ! solana cluster-version --url "$RPC" >/dev/null 2>&1; then
  echo "==> starting surfpool (headless, offline; logs: $LOG)"
  # --offline: no remote datasource (isolated). --no-deploy: we deploy manually.
  # Default airdrop funds ~/.config/solana/id.json (the deployer).
  surfpool start --no-tui --offline --no-deploy --port "$PORT" >"$LOG" 2>&1 &
  SURFPOOL_PID=$!
  for _ in $(seq 1 60); do solana cluster-version --url "$RPC" >/dev/null 2>&1 && break; sleep 1; done
  solana cluster-version --url "$RPC" >/dev/null 2>&1 || { echo "surfpool did not come up"; tail -40 "$LOG"; exit 1; }
fi

echo "==> deploying program"
solana airdrop 100 --url "$RPC" >/dev/null 2>&1 || true
solana program deploy --url "$RPC" --program-id "$PROGRAM_KP" "$SO"

echo "==> preparing operator keypair"
[ -f "$OPERATOR_KEYPAIR" ] || solana-keygen new --no-bip39-passphrase --force --silent -o "$OPERATOR_KEYPAIR"
solana airdrop 100 "$(solana-keygen pubkey "$OPERATOR_KEYPAIR")" --url "$RPC" >/dev/null 2>&1 || true

echo "==> running end-to-end example (FEE_BPS=$FEE_BPS)"
cd "$ROOT/backend"
SQLX_OFFLINE=true RPC_URL="$RPC" PROGRAM_ID="$PROGRAM_ID" \
  OPERATOR_KEYPAIR="$OPERATOR_KEYPAIR" FEE_BPS="$FEE_BPS" \
  cargo run --example e2e_localnet

echo "==> surfpool integration OK"
