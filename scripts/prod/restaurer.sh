#!/bin/bash
# Restaure une sauvegarde (dump pg_dump -Fc).
#
#   scripts/prod/restaurer.sh sauvegardes/base-AAAAMMJJ-HHMMSS.dump
#       -> crée la base « gestionnaire_restaure » à côté de « gestionnaire » (rien n'est écrasé) ;
#          pour la regarder : docker exec -it gestionnaire-prod-db-1 psql -U gestionnaire gestionnaire_restaure
#   scripts/prod/restaurer.sh DUMP --base gestionnaire --ecraser
#       -> REMPLACE la base « gestionnaire ». Arrêter l'appli avant :
#          scripts/prod/prod.sh stop app worker
#
# Variables : CONTENEUR_DB=gestionnaire-prod-db-1   UTILISATEUR_DB=gestionnaire
set -euo pipefail
export MSYS_NO_PATHCONV=1   # Git Bash : ne pas transformer les chemins Linux passés à docker

CONTENEUR_DB=${CONTENEUR_DB:-gestionnaire-prod-db-1}
UTILISATEUR_DB=${UTILISATEUR_DB:-gestionnaire}

dump=""
base="gestionnaire_restaure"
ecraser=0
while [ $# -gt 0 ]; do
  case "$1" in
    --base) base=$2; shift 2 ;;
    --ecraser) ecraser=1; shift ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    -*) echo "Option inconnue : $1" >&2; exit 2 ;;
    *) dump=$1; shift ;;
  esac
done
[ -n "$dump" ] || { echo "Usage : restaurer.sh DUMP [--base NOM] [--ecraser]" >&2; exit 2; }
[ -f "$dump" ] || { echo "Dump introuvable : $dump" >&2; exit 1; }
[[ "$base" =~ ^[a-z_][a-z0-9_]*$ ]] || { echo "Nom de base invalide : $base" >&2; exit 2; }

psql_db() { docker exec -i "$CONTENEUR_DB" psql -U "$UTILISATEUR_DB" -d postgres -v ON_ERROR_STOP=1 -tA "$@"; }

existe=$(psql_db -c "SELECT 1 FROM pg_database WHERE datname = '$base'")
if [ -n "$existe" ]; then
  if [ "$ecraser" -ne 1 ]; then
    echo "La base « $base » existe déjà. Choisir un autre nom (--base) ou ajouter --ecraser." >&2
    exit 1
  fi
  echo "Suppression de la base « $base »."
  psql_db -c "DROP DATABASE \"$base\" WITH (FORCE)"
fi

echo "Création de « $base » et restauration de $dump."
psql_db -c "CREATE DATABASE \"$base\""
# --no-owner : les objets appartiennent à l'utilisateur qui restaure.
docker exec -i "$CONTENEUR_DB" pg_restore -U "$UTILISATEUR_DB" -d "$base" --no-owner --exit-on-error < "$dump"
echo "Base « $base » restaurée : $(psql_db -d "$base" -c "SELECT count(*) FROM mail") mails."
echo "Terminé."
