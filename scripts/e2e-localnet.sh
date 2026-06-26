#!/usr/bin/env bash
# Phase 7 settlement demo: spin up a local validator, deploy the program, and run
# the end-to-end flow (deposit → bet both sides → resolve → claim → withdraw) plus
# the refund edge case. Idempotent-ish; safe to re-run.
#
# Prereqs: `anchor build` in /contract (produces target/deploy/polana.{so,-keypair.json}),
# plus solana-test-validator and cargo on PATH.
set -euo pipefail

RPC="${RPC_URL:-http://127.0.0.1:8899}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OPERATOR_KEYPAIR="${OPERATOR_KEYPAIR:-/tmp/polana-operator.json}"
PROGRAM_ID="6fcuhMvkxYbLbge6NiToVHqfj2m59EZV54Zngw8CBbwp"
SO="$ROOT/contract/target/deploy/polana.so"
PROGRAM_KP="$ROOT/contract/target/deploy/polana-keypair.json"

[ -f "$SO" ] || { echo "missing $SO — run 'anchor build' in /contract first"; exit 1; }

if ! solana cluster-version --url "$RPC" >/dev/null 2>&1; then
  echo "==> starting solana-test-validator (logs: /tmp/polana-validator.log)"
  ( cd "$(mktemp -d)" && solana-test-validator --reset --quiet >/tmp/polana-validator.log 2>&1 & )
  for _ in $(seq 1 40); do solana cluster-version --url "$RPC" >/dev/null 2>&1 && break; sleep 1; done
fi

echo "==> funding deployer + deploying program"
solana airdrop 100 --url "$RPC" >/dev/null 2>&1 || true
solana program deploy --url "$RPC" --program-id "$PROGRAM_KP" "$SO"

echo "==> preparing operator keypair"
[ -f "$OPERATOR_KEYPAIR" ] || solana-keygen new --no-bip39-passphrase --force --silent -o "$OPERATOR_KEYPAIR"
solana airdrop 100 "$(solana-keygen pubkey "$OPERATOR_KEYPAIR")" --url "$RPC" >/dev/null 2>&1 || true

echo "==> running end-to-end example"
cd "$ROOT/backend"
SQLX_OFFLINE=true RPC_URL="$RPC" PROGRAM_ID="$PROGRAM_ID" OPERATOR_KEYPAIR="$OPERATOR_KEYPAIR" \
  cargo run --example e2e_localnet
