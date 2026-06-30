#!/usr/bin/env bash
# Phase 8 — deploy the Polana program to Solana devnet (CLAUDE.md §9).
#
# Idempotent: the first run deploys; later runs UPGRADE the same program id (the
# deploy keypair must be the program's upgrade authority). NEVER targets mainnet.
#
# Prereqs:
#   - `solana`, `anchor`, `cargo` on PATH
#   - a deploy keypair with enough devnet SOL (~5 SOL for a fresh deploy of the
#     ~320 KB program; upgrades cost less). Devnet airdrops are rate-limited —
#     you may need https://faucet.solana.com or several `solana airdrop` tries.
#
# Usage:
#   scripts/deploy-devnet.sh                       # uses the default solana keypair
#   DEPLOY_KEYPAIR=~/devnet.json scripts/deploy-devnet.sh
set -euo pipefail

RPC="${RPC_URL:-https://api.devnet.solana.com}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEPLOY_KEYPAIR="${DEPLOY_KEYPAIR:-$HOME/.config/solana/id.json}"
SO="$ROOT/contract/target/deploy/polana.so"
PROGRAM_KP="$ROOT/contract/target/deploy/polana-keypair.json"

# Safety: refuse anything that looks like mainnet (CLAUDE.md §2).
case "$RPC" in
  *mainnet*|*api.mainnet-beta*) echo "refusing to deploy to mainnet ($RPC)"; exit 1 ;;
esac

echo "==> building program"
( cd "$ROOT/contract" && NO_DNA=1 anchor build )
[ -f "$SO" ] || { echo "missing $SO after build"; exit 1; }

PROGRAM_ID="$(solana address -k "$PROGRAM_KP")"
DEPLOYER="$(solana address -k "$DEPLOY_KEYPAIR")"
echo "    program id : $PROGRAM_ID"
echo "    deployer   : $DEPLOYER"
echo "    cluster    : $RPC"

# Confirm declare_id! matches the program keypair (a mismatch bricks every PDA/ix).
DECLARED="$(grep -oE 'declare_id!\("[^"]+"\)' "$ROOT/contract/programs/polana/src/lib.rs" | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}')"
if [ "$DECLARED" != "$PROGRAM_ID" ]; then
  echo "ERROR: declare_id! ($DECLARED) != program keypair ($PROGRAM_ID)."
  echo "       Run 'anchor keys sync' in /contract and rebuild."
  exit 1
fi

BAL="$(solana balance --url "$RPC" -k "$DEPLOY_KEYPAIR" | awk '{print $1}')"
echo "    deployer balance: $BAL SOL"
if awk "BEGIN{exit !($BAL < 5)}"; then
  echo "    (low balance — attempting an airdrop; rate limits may apply)"
  solana airdrop 2 --url "$RPC" -k "$DEPLOY_KEYPAIR" 2>&1 | tail -1 || true
fi

echo "==> deploying / upgrading program to devnet"
solana program deploy \
  --url "$RPC" \
  --keypair "$DEPLOY_KEYPAIR" \
  --program-id "$PROGRAM_KP" \
  "$SO"

echo
echo "==> deployed. Next steps:"
echo "    1) Point the backend at devnet (backend/.env):"
echo "         RPC_URL=$RPC"
echo "         PROGRAM_ID=$PROGRAM_ID"
echo "         OPERATOR_KEYPAIR=<path to a funded operator keypair>"
echo "         FEE_BPS=<0-1000>          # optional protocol fee"
echo "         ADMIN_PUBKEYS=<operator pubkey or your admin wallet>"
echo "    2) Fund the operator (it pays gas): solana airdrop 2 <operator> --url $RPC"
echo "    3) Start the backend — it runs 'initialize' on first boot (operator = admin)."
echo "    See DEPLOY.md for the full runbook."
