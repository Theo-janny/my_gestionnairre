# Migration du gestionnaire de mails vers le serveur Hestia

> Document de passation pour l'assistant (Claude) qui travaille **dans ce projet**.
> Rédigé le 28/11/2026 depuis la session d'installation du serveur (`../hestia`).
> **Claude : lis tout, puis propose un plan à Théo avant de toucher au code.** Théo n'est pas
> expert : explique chaque étape simplement, et **demande avant toute commande destructive**
> (suppression de volume, écrasement de base, `down -v`…).

## 1. Objectif

Aujourd'hui l'appli tourne sur le PC Windows de Théo, en mode développement (`compose.yaml`,
`cargo run` dans le conteneur `rust:1`). On veut qu'elle tourne **en production sur le Serveur
Hestia**, toujours allumé, et que le PC Windows ne reste que la **Machine IA** (Ollama + GPU),
comme prévu par `docs/adr/0002-machine-ia-separee-via-file.md`.

Après migration :
- **Hestia** : base Postgres, `gestionnaire serveur` (interface web + Synchro de minuit),
  `gestionnaire worker` (tri), sauvegardes nocturnes.
- **PC Windows** : Ollama seulement. Éteint, les mails restent « non triés » et sont traités à
  son retour (déjà géré par la file).
- Accès à l'interface : **uniquement par Tailscale, en HTTPS**, aucun port ouvert sur la box.

## 2. Le serveur Hestia (état au 28/11/2026)

| Élément | Valeur |
|---|---|
| Machine | Dell OptiPlex 7000 Micro, i7-12700 (limité à 45 W), 32 Go RAM, NVMe 1 To, **pas de GPU dédié** |
| Système | Debian 13, utilisateur `theo` |
| Adresses | LAN `192.168.1.120` (bail statique Freebox), Tailscale `hestia` / `100.83.202.64` |
| SSH | `ssh theo@192.168.1.120` (ou `theo@hestia` par Tailscale), par clé |
| Docker | 29.10 + Compose v5.8, `theo` est dans le groupe `docker` |
| Pare-feu | ufw : tout entrant refusé sauf SSH (LAN + `tailscale0`) |
| Config | `~/homelab` (git) + `~/homelab/NOTES.md`, à mettre à jour après la migration |

Règles du serveur à respecter :
- **Docker contourne ufw** : ne publier **aucun port** (`ports:`) sur toutes les interfaces. Si un
  port est vraiment nécessaire, le lier à `127.0.0.1`. L'accès passe par un conteneur Tailscale.
- Mots de passe et secrets : dans `.env.prod` (droits `600`, hors git), copie dans Vaultwarden.
  Jamais en clair dans `NOTES.md` ni dans git.
- Le projet **sport** (`../sport`) est déjà déployé de cette façon sur Hestia : s'en inspirer
  (`compose.prod.yaml`, `scripts/prod/`, `docs/production.md`). Ne pas réutiliser ses noms de
  projet, volumes ni réseaux.

## 3. Ce qui manque aujourd'hui

1. **Le projet n'est pas dans git.** Faire `git init` d'abord (vérifier que `.gitignore` exclut
   bien `.env`, `.env.prod` et `/target`), premier commit, puis un dépôt GitHub privé si Théo le
   souhaite. Le serveur récupérera le code par `git clone` / `git pull`.
2. **Pas d'image de production.** Écrire un `Dockerfile` multi-étapes : compilation en
   `rust:1` (avec `SQLX_OFFLINE=true` + `cargo sqlx prepare` si les requêtes `query!` en ont
   besoin), puis image finale minimale (`debian:trixie-slim` + `ca-certificates`) qui lance le
   binaire en utilisateur non root. Les migrations sont dans `migrations/`. Vérifier qu'elles
   s'appliquent au démarrage, sinon prévoir une commande.
3. **Pas de `compose.prod.yaml`.** Nom de projet `gestionnaire-prod`. Services :
   - `db` : `postgres:17`, réseau interne seulement, volume `db-data`, healthcheck.
   - `app` : `gestionnaire serveur` (écoute `0.0.0.0:8080` dans le conteneur, rien de publié).
   - `worker` : `gestionnaire worker` (sans `--une-passe`), qui attend les mails en file.
   - `tailscale` : sidecar `tailscale/tailscale:stable` avec `TS_SERVE_CONFIG` qui envoie
     `https://mails.<tailnet>.ts.net` vers `app:8080` (modèle : `../sport/deploy/tailscale-serve.json`).
     Sous Linux, pas besoin de `TS_USERSPACE`.
   - `sauvegarde` : `pg_dump -Fc` chaque nuit, rotation 14 jours, dans un dossier de l'hôte
     (modèle : `../sport/scripts/prod/sauvegarde.sh`).
   - Durcissement comme sport : `restart: unless-stopped`, `cap_drop: [ALL]`,
     `no-new-privileges`, `read_only` quand c'est possible, `mem_limit`, logs limités.
4. **Cookie `Secure`.** `src/web/auth.rs` n'ajoute pas `Secure` car l'interface était en HTTP.
   Derrière `tailscale serve`, elle sera en HTTPS : ajouter `Secure` (par exemple via une
   variable `COOKIE_SECURE=true` en production).
5. **Google Agenda.** `GOOGLE_REDIRECT_URI` vaut par défaut `http://localhost:8080/google/retour`.
   En production : `https://mails.<tailnet>.ts.net/google/retour`, **à ajouter aussi dans la
   console Google Cloud** (client OAuth → URI de redirection autorisés). Voir `docs/google-agenda.md`.
6. **Ollama.** `OLLAMA_URL` doit pointer vers le PC Windows par Tailscale :
   `http://<nom-tailscale-du-PC>:11434`. Nom à confirmer avec Théo (`pc-theo` probablement,
   `tailscale status` sur Hestia). Côté PC : Ollama n'écoute que sur `127.0.0.1` par défaut. Il
   faut définir `OLLAMA_HOST=0.0.0.0:11434` (variable d'environnement utilisateur, puis relancer
   Ollama) et une règle du pare-feu Windows qui n'autorise le port 11434 **que depuis
   `100.64.0.0/10` (Tailscale)**. Ce réglage sert aussi au projet sport : se coordonner.
7. **Réveil du PC (facultatif, plus tard).** L'ADR 0002 prévoit le Wake-on-LAN. Le script
   `../rdp_maison/Wake-PC.ps1` réveille déjà le PC par l'API Freebox. On pourra porter cette
   logique côté serveur quand la file contient des mails en attente. Ce n'est pas bloquant pour
   la migration.

## 4. Bascule des données (une seule fois)

Le volume de dev s'appelle `gestionnaire_db` (environ 125 Mo).

1. Garder **la même `CLE_CHIFFREMENT`** que dans `.env` : sinon les mots de passe des Boîtes mail
   enregistrés deviennent illisibles. La copier aussi dans Vaultwarden.
2. Sur le PC : arrêter tout ce qui synchronise (pas de `sync` ni `serveur` en parallèle :
   deux Synchros sur les mêmes boîtes feraient des doublons), puis
   `docker compose exec db pg_dump -U gestionnaire -Fc gestionnaire > gestionnaire.dump`.
3. Copier `gestionnaire.dump` et `.env.prod` sur Hestia (`scp`, puis `chmod 600 .env.prod`).
4. Sur Hestia : démarrer `db` seule, `pg_restore` dans la base vide, puis démarrer le reste.
5. Vérifier : connexion à l'interface, nombre de mails identique (`gestionnaire etat` des deux
   côtés), une Synchro manuelle, un mail trié quand le PC est allumé, Google Agenda relié.
6. Ne plus lancer l'appli sur le PC : Hestia devient la seule source de vérité.

## 5. Sauvegardes

Les dumps nocturnes restent sur le même disque que la base. La sauvegarde hors machine
(restic vers disque USB + cloud chiffré) sera mise en place pour tout Hestia depuis
`~/homelab`. Il suffit que les dumps soient dans un dossier prévisible, par exemple
`~/apps/gestionnaire/sauvegardes`, et de le noter dans `~/homelab/NOTES.md`.

## 6. Critères de fin (état au 29/11/2026 : déployé sur https://mails.tail69a290.ts.net)

- [x] Projet dans git, `.env*` exclus
- [x] `Dockerfile` + `compose.prod.yaml` + doc `docs/production.md` (démarrer, mettre à jour, restaurer)
- [x] Testé en local sur le PC (`127.0.0.1` seulement) avant le serveur
- [ ] Déployé sur Hestia, accessible en `https://mails.<tailnet>.ts.net` depuis le téléphone de Théo
- [x] `docker ps` sur Hestia : aucun port publié
- [ ] Tri fonctionnel avec Ollama sur le PC ; PC éteint → mails en file, traités au retour
- [ ] Données migrées et vérifiées, ancienne instance arrêtée sur le PC
- [x] Sauvegarde nocturne présente, **une restauration testée** dans une base à part
- [x] `~/homelab/NOTES.md` mis à jour (chemin, URL, nom des volumes, où sont les dumps)
