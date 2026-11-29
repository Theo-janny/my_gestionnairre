-- Connexion à l'interface : mot de passe provisoire à changer, et sessions.
ALTER TABLE utilisateur ADD COLUMN doit_changer_mdp BOOLEAN NOT NULL DEFAULT true;

CREATE TABLE session (
    -- SHA-256 du jeton envoyé dans le cookie : la base ne contient jamais le jeton lui-même.
    jeton_sha256    BYTEA PRIMARY KEY,
    utilisateur_id  BIGINT NOT NULL REFERENCES utilisateur(id) ON DELETE CASCADE,
    cree_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    expire_le       TIMESTAMPTZ NOT NULL
);
CREATE INDEX session_utilisateur ON session (utilisateur_id);
