# Production sur le Serveur Hestia

L'appli tourne sur **Hestia** (Debian 13, toujours allumé). Le PC Windows n'est plus que la
**Machine IA** (Ollama). Interface : **https://mails.tail69a290.ts.net**, uniquement par Tailscale.

| Service | Rôle |
|---|---|
| `db` | PostgreSQL 17, volume `gestionnaire-prod_db-data`, réseau interne seulement |
| `app` | `gestionnaire serveur` : interface web + Synchro automatique de minuit (heure de Paris) |
| `worker` | `gestionnaire worker` : trie la file dès qu'Ollama répond ; PC éteint → mails « non triés » en attente |
| `tailscale` | HTTPS `https://mails.<tailnet>.ts.net` vers `app:8080` (profil `tailscale`), volume `gestionnaire-prod_tailscale-etat` |
| `sauvegarde` | `pg_dump -Fc` chaque nuit (02:30 UTC) dans `DOSSIER_SAUVEGARDES`, 14 jours conservés |

Aucun port n'est publié (Docker contourne ufw) : `docker ps` ne doit rien montrer dans la colonne PORTS.

Accès SSH : `ssh theo@192.168.1.120` (ou `theo@hestia` par Tailscale).

Emplacements sur Hestia :
- Code : `~/apps/gestionnaire/app` (clone git) ; secrets : `~/apps/gestionnaire/app/.env.prod` (droits 600, copie dans Vaultwarden).
- Dumps : `~/apps/gestionnaire/sauvegardes`.
- Code : dépôt privé `github.com/Theo-janny/my_gestionnairre`, clé de déploiement lecture seule `~/.ssh/github_gestionnaire`.

Mise en service : 29/11/2026 (bilan dans `MIGRATION.md`, section 7).

## Commandes courantes (sur Hestia, dans `~/apps/gestionnaire/app`)

```bash
scripts/prod/prod.sh --profile tailscale up -d --build   # démarrer / appliquer une mise à jour
scripts/prod/prod.sh ps                                  # état des services
scripts/prod/prod.sh logs -f --tail 100 app worker       # journaux
scripts/prod/prod.sh exec app gestionnaire etat          # répartition des mails et état de la file
scripts/prod/prod.sh exec app gestionnaire utilisateur --help
scripts/prod/prod.sh exec sauvegarde /sauvegarde.sh maintenant   # sauvegarde immédiate
```

**Mettre à jour** : `git pull`, puis `scripts/prod/prod.sh --profile tailscale up -d --build`.
Les migrations de la base s'appliquent toutes seules au démarrage de l'appli.

## Machine IA (Ollama sur le PC)

- `OLLAMA_URL=http://100.124.102.66:11434` : adresse Tailscale de `pc-theo` (IP plutôt que nom :
  pas de dépendance au DNS Tailscale dans les conteneurs).
- Sur le PC, Ollama est lancé par la tâche planifiée « Ollama serveur » (`../hestia/ollama-tache.ps1`)
  avec `OLLAMA_HOST=0.0.0.0:11434`, et la règle du pare-feu « Ollama (Tailscale) » n'autorise le
  port 11434 que depuis `100.64.0.0/10`.
- Vérifier depuis Hestia : `curl -s http://100.124.102.66:11434/api/tags | head -c 200`.
- PC éteint : le worker journalise « Machine IA injoignable » et réessaie toutes les 30 s ; rien n'est perdu.

## Google Agenda

`GOOGLE_REDIRECT_URI=https://mails.tail69a290.ts.net/google/retour`, à déclarer aussi dans la
console Google Cloud (client OAuth « Gestionnaire de mails » → URI de redirection autorisés).
L'écran de consentement est en mode **Test** : l'autorisation expire tous les 7 jours, il faut alors
recliquer « Connecter Google Agenda » (voir `docs/google-agenda.md`).

## Première installation

1. Console Tailscale (https://login.tailscale.com/admin) : MagicDNS et HTTPS Certificates activés
   (déjà fait pour sport). Créer une clé d'authentification (Settings → Keys, non réutilisable)
   pour `TS_AUTHKEY`.
2. Sur Hestia :
   ```bash
   mkdir -p ~/apps/gestionnaire/sauvegardes && sudo chown 10001 ~/apps/gestionnaire/sauvegardes
   GIT_SSH_COMMAND='ssh -i ~/.ssh/github_gestionnaire -o IdentitiesOnly=yes' \n     git clone git@github.com:Theo-janny/my_gestionnairre.git ~/apps/gestionnaire/app && cd ~/apps/gestionnaire/app
   # copier .env.prod depuis le PC (scp), puis :
   chmod 600 .env.prod
   ```
3. Bascule des données : voir ci-dessous. Puis `scripts/prod/prod.sh --profile tailscale up -d --build`.

## Bascule des données depuis le PC (une seule fois)

1. Sur le PC : plus aucune instance qui synchronise (`docker compose ps`, pas de `serveur` ni de `sync`
   lancés), puis :
   `docker compose exec -T db pg_dump -U gestionnaire -Fc gestionnaire > gestionnaire.dump`
   et `docker compose run --rm app etat` pour noter les chiffres.
2. `scp gestionnaire.dump .env.prod theo@hestia:~/apps/gestionnaire/app/`
3. Sur Hestia : `scripts/prod/prod.sh up -d db`, puis
   `scripts/prod/restaurer.sh gestionnaire.dump --base gestionnaire --ecraser`
   (la base vient d'être créée vide par Postgres : rien de réel n'est écrasé).
4. `scripts/prod/prod.sh --profile tailscale up -d --build`, puis `scripts/prod/prod.sh exec app gestionnaire etat` :
   mêmes chiffres que sur le PC.
5. Supprimer `gestionnaire.dump` de Hestia et du PC une fois tout vérifié (il contient les mails).

## Restaurer une sauvegarde

```bash
# Essai sans risque : restaure dans une base à part « gestionnaire_restaure »
scripts/prod/restaurer.sh ~/apps/gestionnaire/sauvegardes/base-AAAAMMJJ-HHMMSS.dump
docker exec -it gestionnaire-prod-db-1 psql -U gestionnaire gestionnaire_restaure -c 'SELECT count(*) FROM mail'
docker exec -it gestionnaire-prod-db-1 psql -U gestionnaire -d postgres -c 'DROP DATABASE gestionnaire_restaure'

# Vraie restauration (remplace la base) :
scripts/prod/prod.sh stop app worker
scripts/prod/restaurer.sh DUMP --base gestionnaire --ecraser
scripts/prod/prod.sh --profile tailscale up -d
```

La `CLE_CHIFFREMENT` doit être celle d'origine pour relire les mots de passe des Boîtes mail.

## Test local sur le PC

`scripts/prod/prod.sh --local up -d --build` : interface sur http://127.0.0.1:8081 (HTTP, sans
Tailscale ni cookie Secure). Arrêter avec `scripts/prod/prod.sh --local down` (sans `-v` pour garder
les volumes, ou avec `-v` pour tout effacer une fois le test fini).
