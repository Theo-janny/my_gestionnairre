-- Version HTML du mail, affichée isolée (iframe sandbox + CSP) dans l'interface.
ALTER TABLE mail ADD COLUMN corps_html TEXT;
