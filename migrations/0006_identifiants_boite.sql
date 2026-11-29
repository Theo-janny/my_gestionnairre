-- Identifiants de connexion de chaque Boîte mail, pour en avoir plusieurs par Utilisateur.
-- Le mot de passe est chiffré (AES-256-GCM, clé hors base : CLE_CHIFFREMENT).
ALTER TABLE boite_mail
    ADD COLUMN identifiant_imap  TEXT,
    ADD COLUMN secret_chiffre    BYTEA,
    ADD COLUMN derniere_erreur   TEXT,
    ADD COLUMN ajoutee_le        TIMESTAMPTZ NOT NULL DEFAULT now();
