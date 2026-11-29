-- Schéma initial : Utilisateurs, Boîtes mail, copie locale des mails, file de tâches pour la Machine IA.

CREATE TABLE utilisateur (
    id                 BIGSERIAL PRIMARY KEY,
    identifiant        TEXT NOT NULL UNIQUE,
    -- argon2 ; renseigné quand l'interface (et la connexion) existera.
    mot_de_passe_hash  TEXT,
    cree_le            TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE boite_mail (
    id              BIGSERIAL PRIMARY KEY,
    utilisateur_id  BIGINT NOT NULL REFERENCES utilisateur(id) ON DELETE CASCADE,
    adresse         TEXT NOT NULL UNIQUE,
    fournisseur     TEXT NOT NULL CHECK (fournisseur IN ('gmail', 'outlook', 'imap')),
    imap_host       TEXT NOT NULL,
    imap_port       INTEGER NOT NULL DEFAULT 993,
    -- Curseur de synchronisation de la boîte de réception (IMAP UIDVALIDITY + dernier UID vu).
    uid_validity    BIGINT,
    dernier_uid     BIGINT NOT NULL DEFAULT 0,
    synchro_le      TIMESTAMPTZ
);

CREATE TABLE mail (
    id                 BIGSERIAL PRIMARY KEY,
    boite_mail_id      BIGINT NOT NULL REFERENCES boite_mail(id) ON DELETE CASCADE,
    dossier            TEXT NOT NULL DEFAULT 'INBOX',
    uid_validity       BIGINT NOT NULL,
    uid                BIGINT NOT NULL,
    message_id         TEXT,
    expediteur_nom     TEXT,
    expediteur_adresse TEXT,
    objet              TEXT NOT NULL,
    date_envoi         TIMESTAMPTZ,
    corps_texte        TEXT NOT NULL,
    -- Indices d'envoi de masse lus dans les en-têtes (List-Unsubscribe, List-Id, Precedence).
    signal_masse       BOOLEAN NOT NULL,
    categorie          TEXT CHECK (categorie IN ('Important', 'Perso', 'Factures/Admin', 'Notifications', 'Pubs')),
    -- Probabilité donnée par le modèle à la Catégorie choisie (0..1).
    confiance          REAL,
    trie_le            TIMESTAMPTZ,
    recu_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (boite_mail_id, dossier, uid_validity, uid)
);

CREATE INDEX mail_boite_date ON mail (boite_mail_id, date_envoi DESC);
CREATE INDEX mail_categorie ON mail (boite_mail_id, categorie);

-- File de travail de la Machine IA (voir docs/adr/0002).
CREATE TABLE tache_ia (
    id          BIGSERIAL PRIMARY KEY,
    type        TEXT NOT NULL CHECK (type IN ('tri', 'brouillon')),
    mail_id     BIGINT NOT NULL REFERENCES mail(id) ON DELETE CASCADE,
    -- Plus grand = plus urgent. Nouveaux mails avant l'historique.
    priorite    INTEGER NOT NULL,
    statut      TEXT NOT NULL DEFAULT 'en_attente'
                CHECK (statut IN ('en_attente', 'en_cours', 'faite', 'echec')),
    tentatives  INTEGER NOT NULL DEFAULT 0,
    pas_avant   TIMESTAMPTZ,
    erreur      TEXT,
    cree_le     TIMESTAMPTZ NOT NULL DEFAULT now(),
    prise_le    TIMESTAMPTZ,
    finie_le    TIMESTAMPTZ,
    UNIQUE (type, mail_id)
);

CREATE INDEX tache_ia_a_faire ON tache_ia (priorite DESC, id) WHERE statut = 'en_attente';
