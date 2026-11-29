#!/bin/bash
# Sauvegardes de la pile de production (service `sauvegarde`).
#   sauvegarde.sh             boucle : une sauvegarde par jour, après SAUVEGARDE_HEURE (UTC).
#                             Si la machine était arrêtée à l'heure prévue, la sauvegarde part au retour.
#   sauvegarde.sh maintenant  une sauvegarde immédiate :
#                             scripts/prod/prod.sh exec sauvegarde /sauvegarde.sh maintenant
# Produit dans /sauvegardes : base-AAAAMMJJ-HHMMSS.dump (pg_dump -Fc). Garde CONSERVER_JOURS jours.
set -euo pipefail

DOSSIER=${DOSSIER:-/sauvegardes}
CONSERVER_JOURS=${CONSERVER_JOURS:-14}
HEURE=${SAUVEGARDE_HEURE:-02:30}
: "${PGPASSWORD:?PGPASSWORD manquant}"
export PGPASSWORD

journal() { echo "$(date -u +%FT%TZ) sauvegarde : $*"; }

sauvegarder() {
  local h
  h=$(date -u +%Y%m%d-%H%M%S)
  # Fichier partiel puis renommage : un arrêt en cours de route ne laisse pas de faux dump.
  pg_dump -h "${PGHOST:-db}" -U "${PGUSER:-gestionnaire}" -d "${PGDATABASE:-gestionnaire}" -Fc \
    -f "$DOSSIER/base-$h.dump.partiel"
  mv "$DOSSIER/base-$h.dump.partiel" "$DOSSIER/base-$h.dump"
  find "$DOSSIER" -maxdepth 1 \( -name 'base-*.dump' -o -name '*.partiel' \) \
    -mtime "+$((CONSERVER_JOURS - 1))" -delete
  journal "terminée ($h)"
}

if [ "${1:-}" = "maintenant" ]; then
  sauvegarder
  exit 0
fi

journal "boucle démarrée (après $HEURE UTC, $CONSERVER_JOURS jours conservés)"
while true; do
  recente=$(find "$DOSSIER" -maxdepth 1 -name 'base-*.dump' -mmin -1380 | head -n 1)
  aucune=$(find "$DOSSIER" -maxdepth 1 -name 'base-*.dump' | head -n 1)
  if [ -z "$recente" ] && { [ -z "$aucune" ] || [ "$(date -u +%H%M)" -ge "$((10#${HEURE/:/}))" ]; }; then
    sauvegarder || journal "ÉCHEC, nouvel essai dans 10 minutes"
  fi
  sleep 600 &
  wait $!
done
