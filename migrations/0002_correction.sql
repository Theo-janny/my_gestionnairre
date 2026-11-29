-- Catégorie choisie par l'Utilisateur pour un mail. Sert de vérité de référence pour mesurer le tri,
-- et d'exemples donnés au modèle.
CREATE TABLE correction (
    mail_id     BIGINT PRIMARY KEY REFERENCES mail(id) ON DELETE CASCADE,
    categorie   TEXT NOT NULL CHECK (categorie IN ('Important', 'Perso', 'Factures/Admin', 'Notifications', 'Pubs')),
    corrige_le  TIMESTAMPTZ NOT NULL DEFAULT now()
);
