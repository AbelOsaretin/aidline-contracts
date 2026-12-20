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

ADMIN=$(stellar keys address "$IDENTITY")
TOKEN="${2:-$(stellar contract id asset --asset native --network "$NETWORK")}"

echo "Building contract..."
stellar contract build

echo "Deploying with admin $ADMIN and token $TOKEN..."
CONTRACT_ID=$(stellar contract deploy \
  --wasm target/wasm32v1-none/release/aidline.wasm \
  --source "$IDENTITY" \
  --network "$NETWORK" \
  -- \
  --admin "$ADMIN" \
  --token "$TOKEN")

echo "Registering $ADMIN as a verifier..."
stellar contract invoke --id "$CONTRACT_ID" --source "$IDENTITY" --network "$NETWORK" \
  -- add_verifier --verifier "$ADMIN" >/dev/null

cat > .env.testnet <<ENV
AIDLINE_CONTRACT_ID=$CONTRACT_ID
AIDLINE_TOKEN_ID=$TOKEN
AIDLINE_ADMIN=$ADMIN
AIDLINE_NETWORK=$NETWORK
ENV

echo
echo "Deployed: $CONTRACT_ID"
echo "Saved to .env.testnet"
