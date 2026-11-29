-- Adresse principale, Bloc-notes (Tâches) et Rendez-vous extraits des mails par la Machine IA.

ALTER TABLE utilisateur
    ADD COLUMN boite_principale_id BIGINT REFERENCES boite_mail(id) ON DELETE SET NULL;

CREATE TABLE tache (
    id              BIGSERIAL PRIMARY KEY,
    utilisateur_id  BIGINT NOT NULL REFERENCES utilisateur(id) ON DELETE CASCADE,
    mail_id         BIGINT REFERENCES mail(id) ON DELETE SET NULL,
    titre           TEXT NOT NULL,
    echeance        DATE,
    faite           BOOLEAN NOT NULL DEFAULT false,
    origine         TEXT NOT NULL CHECK (origine IN ('ia', 'manuelle')),
    cree_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    faite_le        TIMESTAMPTZ
);
CREATE INDEX tache_utilisateur ON tache (utilisateur_id, faite, echeance);

CREATE TABLE rendez_vous (
    id              BIGSERIAL PRIMARY KEY,
    utilisateur_id  BIGINT NOT NULL REFERENCES utilisateur(id) ON DELETE CASCADE,
    mail_id         BIGINT REFERENCES mail(id) ON DELETE SET NULL,
    titre           TEXT NOT NULL,
    debut           TIMESTAMPTZ NOT NULL,
    fin             TIMESTAMPTZ,
    journee_entiere BOOLEAN NOT NULL DEFAULT false,
    lieu            TEXT,
    statut          TEXT NOT NULL DEFAULT 'suggere'
                    CHECK (statut IN ('suggere', 'ignore', 'envoye', 'echec')),
    -- Identifiant de l'invitation de calendrier : stable, pour pouvoir la modifier ou l'annuler.
    uid_ics         TEXT NOT NULL UNIQUE,
    erreur          TEXT,
    cree_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    envoye_le       TIMESTAMPTZ
);
CREATE INDEX rendez_vous_utilisateur ON rendez_vous (utilisateur_id, statut, debut);

-- Nouvelle sorte de tâche pour la Machine IA.
ALTER TABLE tache_ia DROP CONSTRAINT tache_ia_type_check;
ALTER TABLE tache_ia ADD CONSTRAINT tache_ia_type_check CHECK (type IN ('tri', 'brouillon', 'extraction'));
