# Réveil et extinction automatiques de la Machine IA

> **Fait le 29/11/2026** (session Hestia). Le contrat final diffère un peu de § A.1 : `POST /reveil`
> seul demande un réveil **à 03:00** ; `?maintenant=1` réveille tout de suite (seulement après
> confirmation de l'Utilisateur dans l'interface). Voir `docs/production.md` (Machine IA) et
> `~/homelab/NOTES.md` sur Hestia. Ce document reste pour l'historique.
> **30/11/2026** : § A.4 « personne n'est connecté » ne suffit pas, Windows ouvre la session de Théo
> tout seul à chaque démarrage. Le veilleur ignore désormais une session où personne n'a touché
> souris ni clavier depuis son ouverture (`presence.ps1`, voir `~/homelab/NOTES.md`).

> Document de passation entre le projet **gestionnaire de mails** (`my_gestionairre`) et la
> session **Hestia** (`../hestia`, `~/homelab`). Rédigé le 29/11/2026.
> La partie **A** est à mettre en place côté Hestia et PC (session Hestia). La partie **B** est ce
> que le gestionnaire changera ensuite, une fois A en place. Le contrat entre les deux est en **§ A.1**.

## Objectif

Quand des mails attendent d'être triés et que le PC (Machine IA, Ollama + Qwen) est éteint :
1. Hestia **allume** le PC ;
2. Ollama démarre tout seul, le worker du gestionnaire trie la file ;
3. le PC **s'éteint tout seul** quand il n'a plus rien à faire, **sauf si Théo s'en sert**.

Prévu par `docs/adr/0002-machine-ia-separee-via-file.md`. Aujourd'hui : PC éteint → les mails
restent « non triés » jusqu'à ce que Théo rallume le PC (rien n'est perdu).

Faits utiles :
- PC : `pc-theo`, Tailscale `100.124.102.66`, MAC `B4:2E:99:EC:F8:A8`, sur le même LAN que Hestia.
- Le réveil marche déjà via l'API Freebox : `../rdp_maison/Wake-PC.ps1` (Wake-on-LAN activé sur le PC).
- Ollama : tâche planifiée « Ollama serveur » (`../hestia/ollama-tache.ps1`), déclenchée **à
  l'ouverture de session**, `OLLAMA_HOST=0.0.0.0:11434`, pare-feu « Ollama (Tailscale) ».
- Le projet **sport** utilise aussi Ollama sur ce PC (Bilan de semaine) : le service de réveil peut
  lui servir aussi.

---

## A. À faire côté Hestia et PC (session Hestia)

### A.1 Le contrat dont le gestionnaire a besoin

Un **service de réveil** joignable depuis les conteneurs du gestionnaire :

| Point | Attendu |
|---|---|
| Appel | `POST http://<hôte>:<port>/reveil` (corps vide) |
| Réponse | `202` réveil envoyé (ou déjà en cours) ; `5xx` en cas d'échec. Rien d'autre à lire. |
| Idempotent | Plusieurs appels rapprochés ne posent pas de problème (le service peut ignorer les appels pendant quelques minutes après un réveil). |
| Joignable depuis | les conteneurs `app` et `worker` de `gestionnaire-prod` (et sport si besoin), **pas** depuis le LAN ni le tailnet. |
| Secret | aucun côté gestionnaire si le service n'est joignable que depuis un réseau Docker dédié ; sinon un jeton partagé dans `.env.prod` (en-tête `Authorization: Bearer …`). |

À me communiquer une fois fait : **l'URL exacte**, **le nom du réseau Docker** à rejoindre (ex.
réseau externe `machine-ia`) et le jeton s'il y en a un.

Le gestionnaire ne dépend de rien d'autre : il sait que le PC est réveillé quand Ollama répond.

### A.2 Réveiller le PC depuis Hestia

Points d'attention :
- Docker contourne ufw, et les connexions d'un conteneur vers l'hôte passent par ufw (INPUT) : un
  service qui écoute sur l'hôte risque d'être bloqué, ou au contraire exposé. Le plus simple est un
  petit conteneur `reveil` sur un **réseau Docker externe dédié** (ex. `machine-ia`), sans port publié.
- Un paquet magique envoyé depuis un conteneur en réseau bridge n'atteint pas le LAN en broadcast.
  Deux possibilités :
  - **API Freebox** (comme `Wake-PC.ps1`) : simple HTTPS, marche depuis un conteneur normal. Jeton
    Freebox à mettre dans le `.env` du service (et dans Vaultwarden).
  - Paquet magique direct : il faut alors `network_mode: host` (le conteneur ne peut plus rejoindre
    le réseau dédié) ou un relais sur l'hôte.
- Limiter le rythme (ex. au plus un réveil toutes les 10 min) et journaliser chaque réveil.

### A.3 Ollama doit démarrer sans ouverture de session

Aujourd'hui la tâche « Ollama serveur » se déclenche **à l'ouverture de session** : réveillé par
Hestia, le PC démarre sur l'écran de connexion et Ollama ne tourne pas. La passer **au démarrage**
(« Au démarrage du système », exécuter même si l'utilisateur n'est pas connecté), en gardant
`OLLAMA_HOST=0.0.0.0:11434` et les modèles de l'utilisateur (`OLLAMA_MODELS` si nécessaire,
car un autre compte ne verrait pas `%USERPROFILE%\.ollama`).

Vérifier aussi que Tailscale est connecté **avant** l'ouverture de session (service Windows
« Tailscale », mode « Run unattended » activé), sinon Hestia ne joint pas Ollama.

### A.4 Le PC s'éteint tout seul (sauf si Théo l'utilise)

Recommandé : c'est **le PC qui décide**, pas Hestia (Hestia ne sait pas si Théo joue ou travaille).
Une tâche planifiée sur le PC, toutes les 5 min environ, éteint le PC si **toutes** ces conditions
sont vraies :
- **personne n'est connecté** (aucune session interactive ouverte, ex. `query user` vide) ;
- **Ollama est inactif depuis au moins 15 min** (ex. `ollama ps` vide plusieurs fois de suite :
  Ollama décharge le modèle 5 min après la dernière requête) ;
- le PC est allumé depuis au moins 10 min (laisse le temps au worker de commencer).

Si Théo allume le PC et s'y connecte, il ne s'éteint donc jamais tout seul. Prévoir un moyen simple
de désactiver l'extinction (ex. présence d'un fichier `C:\ProgramData\pas-d-extinction`).

### A.5 Prérequis PC à vérifier
- Wake-on-LAN depuis l'état **éteint** (S5), pas seulement depuis la veille : BIOS + carte réseau.
- Démarrage rapide de Windows : souvent à désactiver pour que le WoL marche depuis l'arrêt.
- Pas de mot de passe BitLocker ou BIOS demandé au démarrage (sinon le PC reste bloqué).

### A.6 Test de bout en bout (côté Hestia)
PC éteint → `POST /reveil` depuis un conteneur sur le réseau dédié → en moins de 3 min environ,
`http://100.124.102.66:11434/api/tags` répond depuis Hestia → sans session ouverte et sans requête
pendant 15 min → le PC s'éteint.

---

## B. Ce que le gestionnaire changera ensuite (de mon côté)

Rien à faire tant que A n'est pas prêt : sans `REVEIL_URL`, le comportement reste celui d'aujourd'hui.

1. **Configuration** : nouvelle variable facultative `REVEIL_URL` (et `REVEIL_JETON` si A.1 en
   prévoit un) dans `.env.prod.example` et `compose.prod.yaml`. Les services `app` et `worker`
   rejoignent le réseau externe donné par la session Hestia.
2. **Quand réveiller** (`src/worker.rs`) : quand Ollama est injoignable (`Unreachable`) **et** que
   des tâches sont en attente, appeler `POST REVEIL_URL`, **au plus une fois toutes les 15 min**.
   Le worker continue ensuite d'essayer toutes les 30 s comme aujourd'hui, jusqu'à ce qu'Ollama
   réponde. Un échec du réveil est journalisé mais n'arrête rien.
   - Cela couvre la Synchro de minuit (de nouveaux mails arrivent → le worker les voit en file →
     réveil) et la Synchro manuelle depuis l'interface.
3. **Délai de connexion** : les clients HTTP vers Ollama (`src/classifier.rs`, `src/extraction.rs`)
   utilisent `reqwest::Client::new()` sans délai. Ajouter un `connect_timeout` (~5 s) pour qu'un PC
   éteint soit détecté vite au lieu de bloquer jusqu'au délai TCP du système (une à deux minutes).
4. **Premier tri après réveil** : le premier appel charge le modèle (plusieurs dizaines de secondes).
   Vérifier qu'aucun délai de requête ne le coupe (garder un délai de requête large, ou aucun).
5. **Interface** : afficher « Machine IA en cours de réveil » dans le bilan de la Synchro quand un
   réveil a été demandé (aujourd'hui : « Machine IA injoignable »).
6. **Docs** : `docs/production.md` (section Machine IA), ADR 0002 (le réveil n'est plus « à terme »),
   `MIGRATION.md` (point 7), `~/homelab/NOTES.md`.
7. **Tests** : test unitaire de la limite « une fois toutes les 15 min » ; test réel : PC éteint,
   Synchro manuelle → PC réveillé → mails triés → PC éteint 15 min plus tard.

Ce que je ne change **pas** : la file, les reprises et la Synchro restent identiques. Le gestionnaire
ne s'occupe jamais d'éteindre le PC.
