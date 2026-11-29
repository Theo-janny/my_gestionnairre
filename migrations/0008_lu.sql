-- État « lu » d'un mail. Repris du fournisseur (drapeau \Seen) à chaque Synchro, sauf si
-- l'Utilisateur l'a changé lui-même dans l'appli (lu_force) : son choix fait alors foi.
ALTER TABLE mail
    ADD COLUMN lu       BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN lu_force BOOLEAN NOT NULL DEFAULT false;
CREATE INDEX mail_non_lus ON mail (boite_mail_id) WHERE NOT lu;
