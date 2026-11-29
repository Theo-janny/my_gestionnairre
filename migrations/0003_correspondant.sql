-- Adresses auxquelles un Utilisateur a déjà écrit, depuis n'importe laquelle de ses Boîtes mail.
-- Un mail venant d'un Correspondant n'est jamais classé en Pubs.
CREATE TABLE correspondant (
    utilisateur_id  BIGINT NOT NULL REFERENCES utilisateur(id) ON DELETE CASCADE,
    adresse         TEXT NOT NULL,  -- en minuscules
    envois          INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (utilisateur_id, adresse)
);

-- Curseur de synchro du dossier des mails envoyés, en plus de celui de la boîte de réception.
ALTER TABLE boite_mail
    ADD COLUMN envoyes_dossier      TEXT,
    ADD COLUMN envoyes_uid_validity BIGINT,
    ADD COLUMN envoyes_dernier_uid  BIGINT NOT NULL DEFAULT 0;

CREATE INDEX mail_expediteur ON mail (lower(expediteur_adresse));
