-- Une boîte dont le serveur a refusé le mot de passe n'est plus retentée tant que l'Utilisateur
-- ne l'a pas ressaisi : certains serveurs bloquent l'IP après quelques échecs.
ALTER TABLE boite_mail ADD COLUMN identifiants_refuses BOOLEAN NOT NULL DEFAULT false;
