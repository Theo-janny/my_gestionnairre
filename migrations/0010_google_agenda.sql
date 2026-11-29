-- Connexion directe à l'API Google Agenda (OAuth), à la place des invitations par mail.

CREATE TABLE agenda_google (
    utilisateur_id  BIGINT PRIMARY KEY REFERENCES utilisateur(id) ON DELETE CASCADE,
    -- Jeton de renouvellement OAuth, chiffré (AES-GCM, comme les mots de passe des boîtes).
    jeton_chiffre   BYTEA NOT NULL,
    -- Adresse du compte Google autorisé, pour l'afficher.
    compte          TEXT,
    connecte_le     TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Demandes d'autorisation en cours : relie le retour de Google à l'Utilisateur qui l'a lancée
-- (le cookie de session SameSite=Strict n'accompagne pas ce retour, qui vient d'un autre site).
CREATE TABLE oauth_demande (
    etat            TEXT PRIMARY KEY,
    utilisateur_id  BIGINT NOT NULL REFERENCES utilisateur(id) ON DELETE CASCADE,
    cree_le         TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Lien vers l'événement créé dans Google Agenda.
ALTER TABLE rendez_vous ADD COLUMN lien_agenda TEXT;
