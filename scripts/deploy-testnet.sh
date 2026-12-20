#!/usr/bin/env bash
# Builds and deploys the Aidline contract to Stellar testnet.
#
# Usage: ./scripts/deploy-testnet.sh <identity> [token_contract_id]
#
# <identity> must exist in the Stellar CLI keystore. It becomes the admin and
# is registered as the first verifier so you can test the full flow.
# If no token is given, the native XLM asset contract is used.
set -euo pipefail

MIN_STELLAR_CLI_VERSION=28.1.0

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  echo "Usage: ./scripts/deploy-testnet.sh <identity> [token_contract_id]"
  echo "Requires Stellar CLI v${MIN_STELLAR_CLI_VERSION} or newer."
  exit 0
fi

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: Stellar CLI not found; install v${MIN_STELLAR_CLI_VERSION} or newer" >&2
  exit 1
fi

if ! STELLAR_CLI_VERSION=$(stellar --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1); then
  echo "error: could not determine Stellar CLI version; install v${MIN_STELLAR_CLI_VERSION} or newer" >&2
  exit 1
fi

if [[ "$(printf '%s\n' "$MIN_STELLAR_CLI_VERSION" "$STELLAR_CLI_VERSION" | sort -V | head -n 1)" != "$MIN_STELLAR_CLI_VERSION" ]]; then
  echo "error: Stellar CLI ${STELLAR_CLI_VERSION} is too old; requires v${MIN_STELLAR_CLI_VERSION} or newer" >&2
  exit 1
fi

IDENTITY="${1:?usage: deploy-testnet.sh <identity> [token_contract_id]}"
NETWORK=testnet
WASM=target/wasm32v1-none/release/aidline.wasm
MIN_BALANCE=10000000 # 1 XLM in stroops, enough for fees and storage

die() {
  echo "error: $*" >&2
  exit 1
}

IDENTITY="${1:?usage: deploy-testnet.sh <identity> [token_contract_id]}"

# ── Pre-flight checks ────────────────────────────────────────────────────────

command -v stellar >/dev/null 2>&1 || die "stellar CLI not found in PATH.
Install it first: https://developers.stellar.org/docs/tools/cli/install-cli
  cargo install --locked stellar-cli"

if ! ADMIN=$(stellar keys address "$IDENTITY" 2>/dev/null); then
  die "identity '$IDENTITY' does not exist in the Stellar CLI keystore.
List identities with:     stellar keys ls
Create and fund one with: stellar keys generate $IDENTITY --network $NETWORK --fund"
fi

if stellar ledger latest --help >/dev/null 2>&1; then
  echo "Checking $NETWORK connectivity..."
  stellar ledger latest --network "$NETWORK" >/dev/null 2>&1 ||
    die "cannot reach the $NETWORK network.
Check your connection and the network config with: stellar doctor"

  echo "Checking that $ADMIN holds $NETWORK XLM..."
  ACCOUNT_JSON=$(stellar ledger entry fetch account --account "$ADMIN" --network "$NETWORK" 2>/dev/null || true)
  if ! grep -q '"balance"' <<<"$ACCOUNT_JSON"; then
    FUNDED=0
    if [[ -t 0 ]]; then
      read -r -p "Account $ADMIN has no balance. Fund it with friendbot now? [y/N] " REPLY || REPLY=""
      if [[ "$REPLY" =~ ^[Yy]$ ]]; then
        stellar keys fund "$IDENTITY" --network "$NETWORK" >/dev/null ||
          die "friendbot funding of $IDENTITY failed"
        FUNDED=1
      fi
    fi
    if [[ "$FUNDED" -eq 0 ]]; then
      die "account $ADMIN is not funded on $NETWORK.
Fund it with: stellar keys fund $IDENTITY --network $NETWORK"
    fi
    ACCOUNT_JSON=$(stellar ledger entry fetch account --account "$ADMIN" --network "$NETWORK" 2>/dev/null || true)
    grep -q '"balance"' <<<"$ACCOUNT_JSON" || die "account $ADMIN still has no balance after funding"
  fi

  BALANCE=$(grep -o '"balance":"[0-9]*"' <<<"$ACCOUNT_JSON" | head -n 1 | tr -dc '0-9')
  [[ -n "$BALANCE" ]] || die "could not read the balance of $ADMIN"
  if (( BALANCE < MIN_BALANCE )); then
    echo "warning: $ADMIN holds ${BALANCE} stroops, less than 1 XLM, so the deploy may fail" >&2
  fi
else
  echo "warning: this stellar CLI has no 'ledger' command, skipping reachability and balance checks" >&2
fi

TOKEN="${2:-}"
if [[ -z "$TOKEN" ]]; then
  TOKEN=$(stellar contract id asset --asset native --network "$NETWORK") ||
    die "could not resolve the native XLM asset contract id on $NETWORK"
fi

# ── Build and deploy ─────────────────────────────────────────────────────────

echo "Building contract..."
stellar contract build ||
  die "stellar contract build failed.
If the wasm32v1-none target is missing: rustup target add wasm32v1-none"
[[ -f "$WASM" ]] || die "build finished but $WASM was not produced"

echo "Deploying with admin $ADMIN and token $TOKEN..."
if ! CONTRACT_ID=$(stellar contract deploy \
  --wasm "$WASM" \
  --source "$IDENTITY" \
  --network "$NETWORK" \
  -- \
  --admin "$ADMIN" \
  --token "$TOKEN"); then
  die "deployment failed.
Check that $IDENTITY is funded on $NETWORK (stellar keys fund $IDENTITY --network $NETWORK)
and that the network is reachable (stellar doctor)."
fi
[[ "$CONTRACT_ID" == C* ]] || die "deploy returned '$CONTRACT_ID' instead of a contract id"

echo "Registering $ADMIN as a verifier..."
if ! stellar contract invoke --id "$CONTRACT_ID" --source "$IDENTITY" --network "$NETWORK" \
  -- add_verifier --verifier "$ADMIN" >/dev/null; then
  die "deployed $CONTRACT_ID but registering $ADMIN as a verifier failed.
Retry with: stellar contract invoke --id $CONTRACT_ID --source $IDENTITY --network $NETWORK -- add_verifier --verifier $ADMIN"
fi

cat > .env.testnet <<ENV
AIDLINE_CONTRACT_ID=$CONTRACT_ID
AIDLINE_TOKEN_ID=$TOKEN
AIDLINE_ADMIN=$ADMIN
AIDLINE_NETWORK=$NETWORK
ENV

grep -Eq '^AIDLINE_CONTRACT_ID=C[A-Z0-9]{55}$' .env.testnet ||
  die ".env.testnet is malformed: AIDLINE_CONTRACT_ID=$CONTRACT_ID"
grep -Eq '^AIDLINE_TOKEN_ID=C[A-Z0-9]{55}$' .env.testnet ||
  die ".env.testnet is malformed: AIDLINE_TOKEN_ID=$TOKEN"
grep -Eq '^AIDLINE_ADMIN=G[A-Z0-9]{55}$' .env.testnet ||
  die ".env.testnet is malformed: AIDLINE_ADMIN=$ADMIN"
grep -Eq '^AIDLINE_NETWORK=testnet$' .env.testnet ||
  die ".env.testnet is malformed: AIDLINE_NETWORK=$NETWORK"

echo
echo "Deployed: $CONTRACT_ID"
echo "Saved to .env.testnet"
