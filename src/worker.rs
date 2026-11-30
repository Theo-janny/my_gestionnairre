//! Exécution des tâches de la file par la Machine IA, en deux temps :
//! 1. le tri de chaque nouveau mail ;
//! 2. l'extraction des Tâches et Rendez-vous des mails récents qui ne sont pas des Pubs.
//! Plusieurs workers peuvent tourner en parallèle : FOR UPDATE SKIP LOCKED évite qu'ils prennent la même tâche.

use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::classifier::{Classifier, Unreachable};
use crate::contexte;
use crate::reveil::Reveil;
use crate::extraction::{self, Extracteur};
use crate::mail::{HeaderSignals, Mail};

const MAX_TENTATIVES: i32 = 3;
const PAUSE_FILE_VIDE: Duration = Duration::from_secs(10);
const REPORT_INJOIGNABLE_SECS: i64 = 30;
/// Seuls les mails des 30 derniers jours sont lus pour le Bloc-notes et l'agenda.
const JOURS_EXTRACTION: i32 = 30;

pub struct BilanTri {
    pub tries: u64,
    pub extraits: u64,
    pub taches: u64,
    pub rendez_vous: u64,
    /// La passe s'est arrêtée parce que la Machine IA ne répondait pas (éteinte ?).
    pub machine_ia_injoignable: bool,
}

pub async fn run(pool: &PgPool, classifier: &Classifier, une_seule_passe: bool, reveil: &Reveil) -> Result<BilanTri> {
    let extracteur = Extracteur::new(
        std::env::var("OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434".into()),
        std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| crate::classifier::MODELE_PAR_DEFAUT.into()),
    );
    let mut bilan = BilanTri { tries: 0, extraits: 0, taches: 0, rendez_vous: 0, machine_ia_injoignable: false };

    // Tâches restées « en cours » après un arrêt brutal : on les remet en attente. Seulement
    // celles prises depuis longtemps, car un autre worker (ou la Synchro) peut être en train
    // d'en traiter une : la lui reprendre ferait le travail deux fois (Tâches en double).
    let reprises = sqlx::query(
        "UPDATE tache_ia SET statut = 'en_attente'
         WHERE statut = 'en_cours' AND (prise_le IS NULL OR prise_le < now() - interval '30 minutes')",
    )
        .execute(pool)
        .await?
        .rows_affected();
    if reprises > 0 {
        eprintln!("{reprises} tâches interrompues remises en attente.");
    }

    let debut = std::time::Instant::now();
    loop {
        // Le tri passe toujours avant l'extraction ; une fois les mails triés, on met en file
        // l'extraction de ceux qui ne sont pas des Pubs.
        let tache = match prendre_tache(pool, "tri").await? {
            Some(t) => Some(t),
            None => {
                mettre_en_file_extractions(pool).await?;
                prendre_tache(pool, "extraction").await?
            }
        };
        let Some((tache_id, type_tache, mail_id, tentatives)) = tache else {
            if une_seule_passe {
                break;
            }
            tokio::time::sleep(PAUSE_FILE_VIDE).await;
            continue;
        };

        let (mail, recu_le, utilisateur_id) = charger_mail(pool, mail_id).await?;
        let resultat: Result<()> = async {
            if type_tache == "tri" {
                let ctx = contexte::charger(pool, mail_id).await?;
                let v = classifier.classify(&mail, &ctx).await?;
                sqlx::query("UPDATE mail SET categorie = $2, confiance = $3, trie_le = now() WHERE id = $1")
                    .bind(mail_id)
                    .bind(v.categorie)
                    .bind(v.confiance)
                    .execute(pool)
                    .await?;
                bilan.tries += 1;
                if bilan.tries % 50 == 0 {
                    eprintln!("{} mails triés ({:.2} s/mail)", bilan.tries, debut.elapsed().as_secs_f64() / bilan.tries as f64);
                }
            } else if let Some(formule) = crate::garde_fous::consignes_pour_l_ia(&mail) {
                // Mail qui donne des consignes à l'IA : on n'en tire ni Tâche ni Rendez-vous.
                eprintln!("Mail {mail_id} qui donne des consignes à l'IA (« {formule} ») : pas d'extraction");
                bilan.extraits += 1;
            } else {
                let e = extracteur.extraire(&mail, recu_le).await?;
                let b = extraction::enregistrer(pool, utilisateur_id, mail_id, &e).await?;
                bilan.extraits += 1;
                bilan.taches += b.taches;
                bilan.rendez_vous += b.rendez_vous;
                if bilan.extraits % 25 == 0 {
                    eprintln!(
                        "{} mails lus pour le Bloc-notes ({} tâches, {} rendez-vous)",
                        bilan.extraits, bilan.taches, bilan.rendez_vous
                    );
                }
            }
            Ok(())
        }
        .await;

        match resultat {
            Ok(()) => {
                sqlx::query("UPDATE tache_ia SET statut = 'faite', finie_le = now(), erreur = NULL WHERE id = $1")
                    .bind(tache_id)
                    .execute(pool)
                    .await?;
            }
            Err(e) if e.is::<Unreachable>() => {
                // Machine IA éteinte ou occupée : on reporte sans compter de tentative, et on
                // demande au Serveur de l'allumer cette nuit (au plus une fois toutes les 15 min).
                eprintln!("{e} — nouvel essai dans {REPORT_INJOIGNABLE_SECS} s");
                reveil.noter_machine_ia(false);
                reveil.demander_nuit().await;
                sqlx::query(
                    "UPDATE tache_ia SET statut = 'en_attente', tentatives = tentatives - 1,
                            pas_avant = now() + make_interval(secs => $2) WHERE id = $1",
                )
                .bind(tache_id)
                .bind(REPORT_INJOIGNABLE_SECS as f64)
                .execute(pool)
                .await?;
                if une_seule_passe {
                    bilan.machine_ia_injoignable = true;
                    break;
                }
                tokio::time::sleep(Duration::from_secs(REPORT_INJOIGNABLE_SECS as u64)).await;
            }
            Err(e) => {
                let statut = if tentatives >= MAX_TENTATIVES { "echec" } else { "en_attente" };
                eprintln!("tâche {tache_id} ({type_tache}, mail {mail_id}) : {e:#} → {statut}");
                sqlx::query("UPDATE tache_ia SET statut = $2, erreur = $3 WHERE id = $1")
                    .bind(tache_id)
                    .bind(statut)
                    .bind(format!("{e:#}"))
                    .execute(pool)
                    .await?;
            }
        }
    }
    eprintln!(
        "Passe terminée en {:.1} s : {} mails triés, {} lus pour le Bloc-notes ({} tâches, {} rendez-vous).",
        debut.elapsed().as_secs_f64(),
        bilan.tries,
        bilan.extraits,
        bilan.taches,
        bilan.rendez_vous
    );
    Ok(bilan)
}

/// Met en file l'extraction des mails récents déjà triés qui ne sont pas des Pubs
/// (la Correction de l'Utilisateur fait foi). Sans effet sur ceux déjà en file ou traités.
async fn mettre_en_file_extractions(pool: &PgPool) -> Result<()> {
    sqlx::query(
        "INSERT INTO tache_ia (type, mail_id, priorite)
         SELECT 'extraction', m.id, 5
         FROM mail m LEFT JOIN correction c ON c.mail_id = m.id
         WHERE coalesce(c.categorie, m.categorie) IS NOT NULL
           AND coalesce(c.categorie, m.categorie) <> 'Pubs'
           AND (m.date_envoi IS NULL OR m.date_envoi >= now() - make_interval(days => $1))
         ON CONFLICT (type, mail_id) DO NOTHING",
    )
    .bind(JOURS_EXTRACTION)
    .execute(pool)
    .await?;
    Ok(())
}

async fn prendre_tache(pool: &PgPool, type_tache: &str) -> Result<Option<(i64, String, i64, i32)>> {
    Ok(sqlx::query_as(
        "UPDATE tache_ia SET statut = 'en_cours', prise_le = now(), tentatives = tentatives + 1
         WHERE id = (
             SELECT t.id FROM tache_ia t JOIN mail m ON m.id = t.mail_id
             WHERE t.statut = 'en_attente' AND t.type = $1
               AND (t.pas_avant IS NULL OR t.pas_avant <= now())
             ORDER BY t.priorite DESC, m.date_envoi DESC NULLS LAST
             LIMIT 1
             FOR UPDATE OF t SKIP LOCKED
         )
         RETURNING id, type, mail_id, tentatives",
    )
    .bind(type_tache)
    .fetch_optional(pool)
    .await?)
}

type LigneMail = (Option<String>, Option<String>, String, String, bool, Option<DateTime<Utc>>, i64);

async fn charger_mail(pool: &PgPool, mail_id: i64) -> Result<(Mail, Option<DateTime<Utc>>, i64)> {
    let (from_name, from_address, subject, body, bulk, recu_le, utilisateur_id): LigneMail = sqlx::query_as(
        "SELECT m.expediteur_nom, m.expediteur_adresse, m.objet, m.corps_texte, m.signal_masse, m.date_envoi,
                b.utilisateur_id
         FROM mail m JOIN boite_mail b ON b.id = m.boite_mail_id WHERE m.id = $1",
    )
    .bind(mail_id)
    .fetch_one(pool)
    .await?;
    let mail = Mail {
        message_id: None,
        from_name,
        from_address,
        subject,
        sent_at: recu_le,
        body,
        html: None,
        de_l_appli: false,
        // Seul l'indicateur global est conservé en base.
        signals: HeaderSignals { list_unsubscribe: bulk, ..Default::default() },
    };
    Ok((mail, recu_le, utilisateur_id))
}
