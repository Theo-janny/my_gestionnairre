# Brancher le serveur mail (Roundcube) sur le gestionnaire de mails de Théo

> Ce document est destiné à l'assistant (Claude ou autre) qui aide à administrer le serveur mail
> où tourne Roundcube. Il décrit ce dont l'application de Théo a besoin, comment le vérifier,
> et ce qu'il faut renvoyer à Théo. **Rien de ce qui est demandé ici ne doit modifier les mails
> existants ni le fonctionnement de Roundcube.**

## Contexte

Théo développe un gestionnaire de mails personnel (une application Rust + PostgreSQL qui tourne
chez lui). Elle se connecte à ses boîtes mail, récupère les mails chaque nuit, les trie avec une IA
locale (rien ne sort de chez lui) et les affiche dans une interface unique.

Une de ses adresses est hébergée sur ce serveur. Roundcube n'est qu'un **webmail** : il lit les
mails via un serveur **IMAP** (probablement Dovecot) qui tourne sur la même machine. C'est à ce
serveur IMAP que l'application de Théo doit se connecter, exactement comme le fait Roundcube.

## Ce dont l'application a besoin

| Besoin | Détail |
|---|---|
| Protocole | IMAP sur TLS implicite (**IMAPS, port 993**). Pas de STARTTLS sur 143, pas d'IMAP en clair. |
| Authentification | Identifiant + mot de passe (`LOGIN` / `AUTH=PLAIN` sous TLS). Pas d'OAuth. |
| Certificat TLS | **Valide et reconnu publiquement** (Let's Encrypt, ou certificat Tailscale `*.ts.net`), dont le nom correspond à l'adresse utilisée pour se connecter. Un certificat auto-signé sera refusé. |
| Accessibilité réseau | Le port 993 doit être joignable **depuis la machine de Théo** (voir « Options d'accès » : Tailscale recommandé). |
| Dossier des envoyés | Le dossier des mails envoyés doit porter l'attribut IMAP **`\Sent`** (RFC 6154, *SPECIAL-USE*). L'application s'en sert pour savoir à qui Théo a déjà écrit. |
| Accès aujourd'hui | **Lecture seule** : l'application n'utilise que `EXAMINE` et `BODY.PEEK`, elle ne marque rien comme lu et ne déplace rien. |
| Accès plus tard | Écriture limitée : déplacer des publicités dans un dossier « Pubs », déposer des brouillons. Les capacités `MOVE` et `UIDPLUS` seront utiles (Dovecot les a par défaut). |

SMTP n'est **pas** nécessaire : l'application n'envoie pas de mails.

## Étapes de vérification (sur le serveur)

Merci de faire ces vérifications **en lecture seule** et de noter les résultats pour la fiche de
retour en fin de document.

1. **Identifier le serveur IMAP et sa version**
   ```sh
   dovecot --version            # si c'est Dovecot
   doveconf -n | head -50       # configuration effective (ne contient pas de mots de passe)
   ```
   Si ce n'est pas Dovecot (Courier, Cyrus, Stalwart, conteneur Mailcow/Mailu…), le noter.

2. **Vérifier que le port 993 écoute, et sur quelle interface**
   ```sh
   sudo ss -tlnp | grep -E ':993|:143'
   ```
   S'il n'écoute que sur `127.0.0.1`, c'est normal (Roundcube est local) : voir « Options d'accès ».

3. **Vérifier le certificat présenté sur 993**
   ```sh
   openssl s_client -connect localhost:993 -servername <nom.du.serveur> </dev/null 2>/dev/null \
     | openssl x509 -noout -subject -issuer -dates -ext subjectAltName
   ```
   Noter l'émetteur (`issuer`), les noms couverts (`subjectAltName`) et la date d'expiration.

4. **Vérifier les capacités et l'attribut `\Sent`** (avec le compte de Théo, mot de passe saisi à la main)
   ```sh
   openssl s_client -quiet -connect localhost:993 -crlf
   a LOGIN <identifiant> <mot_de_passe>
   b CAPABILITY
   c LIST "" "*"
   d LOGOUT
   ```
   - Dans `CAPABILITY`, noter la présence de `SPECIAL-USE`, `MOVE`, `UIDPLUS`.
   - Dans `LIST`, le dossier des envoyés doit apparaître avec `\Sent` dans ses attributs, par
     exemple `* LIST (\HasNoChildren \Sent) "." Sent`.
   - S'il manque, l'ajouter dans la config Dovecot (fichier `15-mailboxes.conf` en général) puis
     recharger (`doveadm reload`) :
     ```
     namespace inbox {
       mailbox Sent {
         special_use = \Sent
       }
     }
     ```
     Adapter `Sent` au nom réel du dossier utilisé par Roundcube (souvent `Sent`, parfois
     `Sent Messages` ou `INBOX.Sent`). Ce changement ne touche aucun mail.

## Options d'accès réseau

### Option A — Tailscale (recommandée)

Théo utilise déjà Tailscale. Rien n'est exposé sur internet.

1. Installer Tailscale sur le serveur mail et le connecter au compte Tailscale du propriétaire
   du serveur.
2. **Partager uniquement cette machine** avec Théo (console Tailscale → *Machines* → la machine →
   *Share…* → inviter Théo). Il la verra dans son propre réseau Tailscale, sans accès au reste
   du réseau local.
3. Optionnel mais conseillé : dans la politique d'accès (ACL) du tailnet, limiter ce partage au
   port 993.
4. Faire écouter Dovecot aussi sur l'interface Tailscale (ou sur toutes les interfaces si le
   pare-feu bloque déjà 993 depuis internet) : `listen = *` dans `dovecot.conf`, puis `doveadm reload`.
5. **Certificat** : le plus simple est un certificat Tailscale pour le nom `machine.tailnet.ts.net`
   (activer *HTTPS Certificates* dans la console Tailscale, puis `sudo tailscale cert <nom>.ts.net`),
   et le déclarer dans Dovecot :
   ```
   ssl_cert = </chemin/<nom>.ts.net.crt
   ssl_key  = </chemin/<nom>.ts.net.key
   ```
   Si Dovecot sert déjà un certificat Let's Encrypt pour le domaine public, on peut le garder et
   ajouter le certificat Tailscale via un bloc `local_name <nom>.ts.net { ... }`.
   Le certificat Tailscale expire au bout de 90 jours : prévoir le renouvellement (`tailscale cert`
   dans une tâche cron mensuelle, puis `doveadm reload`).

L'adresse à transmettre à Théo est alors `<nom>.ts.net`, port 993.

### Option B — Port 993 ouvert sur internet

Seulement si l'option A est impossible. Rediriger le port 993 de la box vers le serveur, avec un
certificat Let's Encrypt valide pour le nom public. Dans ce cas, vérifier qu'une protection
contre les essais de mots de passe est active (fail2ban ou équivalent). Ne **jamais** ouvrir le 143.

## Ce qu'il ne faut pas faire

- Ne pas envoyer le mot de passe du compte dans le même message que la fiche de retour : le
  transmettre à Théo séparément (de vive voix, ou par un autre canal).
- Ne pas désactiver TLS ni autoriser l'authentification en clair pour « faire marcher ».
- Ne pas modifier les dossiers ni les mails du compte : aucune manipulation n'est nécessaire de
  ce côté.
- Ne pas installer de certificat auto-signé : l'application le refusera.

## Fiche de retour à envoyer à Théo

Merci de recopier et de compléter :

```
Logiciel IMAP et version     :
Accès choisi                 : Tailscale / port ouvert
Adresse IMAP à utiliser      :            (ex. serveur.tailnet-xxxx.ts.net)
Port                         : 993
Identifiant IMAP             :            (adresse complète ou nom court ?)
Certificat : émetteur        :
Certificat : noms couverts   :
Certificat : expire le       :
CAPABILITY contient          : SPECIAL-USE [oui/non]  MOVE [oui/non]  UIDPLUS [oui/non]
Dossier des envoyés          : nom = ...   attribut \Sent présent [oui/non]
Limite de connexions par IP  :            (si connue, ex. mail_max_userip_connections)
Remarques                    :
```

Le mot de passe, lui, est à donner séparément.

## Côté Théo, ensuite

Avec ces informations, Théo ajoutera la boîte dans son application (page « Boîtes mail » →
« Autre serveur (IMAP) »). L'application testera la connexion avant d'enregistrer quoi que ce
soit. Les identifiants sont stockés chiffrés et la boîte est relue une fois par nuit, en lecture seule.
