#!/bin/bash
# Raccourci pour la pile de production : docker compose avec .env.prod et compose.prod.yaml.
#   scripts/prod/prod.sh up -d --build
#   scripts/prod/prod.sh --profile tailscale up -d --build   (avec Tailscale)
#   scripts/prod/prod.sh --local up -d --build               (test local : 127.0.0.1:8081)
#   scripts/prod/prod.sh exec app gestionnaire etat
set -euo pipefail
export MSYS_NO_PATHCONV=1   # Git Bash : ne pas transformer les chemins Linux (ex. /sauvegarde.sh)
cd "$(dirname "$0")/../.."
fichiers=(-f compose.prod.yaml)
if [ "${1:-}" = "--local" ]; then
  fichiers+=(-f compose.prod.local.yaml)
  shift
fi
exec docker compose --env-file "${ENV_PROD:-.env.prod}" "${fichiers[@]}" "$@"
