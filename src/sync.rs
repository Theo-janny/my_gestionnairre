//! Synchronisation d'une Boîte mail vers la copie locale (PostgreSQL), et mise en file du tri.
//! Le fournisseur reste la référence : on ne fait qu'ajouter ce qu'on n'a pas encore.

use anyhow::{Context, Result};
use chrono::{Duration, Utc};
use sqlx::PgPool;

use crate::imap_source::{self, Dossier, ImapConfig};
use crate::mail;
use crate::secret;

const BATCH: usize = 100;
/// Mails reçus dans les 30 derniers jours : triés avant l'historique.
const PRIORITE_RECENT: i32 = 10;
const PRIORITE_HISTORIQUE: i32 = 1;

pub struct BoiteMail {
    pub id: i64,
    pub utilisateur_id: i64,
    pub uid_validity: Option<i64>,
    pub dernier_uid: i64,
    pub envoyes_uid_validity: Option<i64>,
    pub envoyes_dernier_uid: i64,
}

pub struct BoiteConfiguree {
    pub boite: BoiteMail,
    pub adresse: String,
    /// Erreur si le mot de passe stocké ne peut pas être déchiffré.
    pub imap: Result<ImapConfig>,
}

type LigneBoite = (i64, i64, String, String, i32, Option<String>, Vec<u8>, Option<i64>, i64, Option<i64>, i64);

/// Toutes les Boîtes mail qui ont des identifiants enregistrés, avec leur configuration IMAP.
/// `utilisateur` limite aux boîtes d'un Utilisateur.
pub async fn boites_configurees(pool: &PgPool, utilisateur: Option<i64>) -> Result<Vec<BoiteConfiguree>> {
    let lignes: Vec<LigneBoite> = sqlx::query_as(
        "SELECT id, utilisateur_id, adresse, imap_host, imap_port, identifiant_imap, secret_chiffre,
                uid_validity, dernier_uid, envoyes_uid_validity, envoyes_dernier_uid
         FROM boite_mail
         WHERE secret_chiffre IS NOT NULL AND NOT identifiants_refuses
           AND ($1::bigint IS NULL OR utilisateur_id = $1)
         ORDER BY utilisateur_id, adresse",
    )
    .bind(utilisateur)
    .fetch_all(pool)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|(id, utilisateur_id, adresse, host, port, identifiant, secret, uv, du, euv, edu)| {
            let imap = secret::dechiffrer(&adresse, &secret).map(|password| ImapConfig {
                host,
                port: port as u16,
                user: identifiant.unwrap_or_else(|| adresse.clone()),
                password,
            });
            BoiteConfiguree {
                boite: BoiteMail {
                    id,
                    utilisateur_id,
                    uid_validity: uv,
                    dernier_uid: du,
                    envoyes_uid_validity: euv,
                    envoyes_dernier_uid: edu,
                },
                adresse,
                imap,
            }
        })
        .collect())
}

/// Enregistre (ou met à jour) une Boîte mail et ses identifiants chiffrés.
/// Refuse une adresse déjà rattachée à un autre Utilisateur.
pub async fn enregistrer_boite(
    pool: &PgPool,
    utilisateur_id: i64,
    adresse: &str,
    fournisseur: &str,
    cfg: &ImapConfig,
) -> Result<i64> {
    let adresse = adresse.trim().to_lowercase();
    let secret = secret::chiffrer(&adresse, &cfg.password)?;
    let identifiant = (cfg.user != adresse).then(|| cfg.user.clone());
    let id: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO boite_mail (utilisateur_id, adresse, fournisseur, imap_host, imap_port, identifiant_imap, secret_chiffre)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (adresse) DO UPDATE
           SET fournisseur = EXCLUDED.fournisseur, imap_host = EXCLUDED.imap_host, imap_port = EXCLUDED.imap_port,
               identifiant_imap = EXCLUDED.identifiant_imap, secret_chiffre = EXCLUDED.secret_chiffre,
               derniere_erreur = NULL, identifiants_refuses = false
           WHERE boite_mail.utilisateur_id = EXCLUDED.utilisateur_id
         RETURNING id",
    )
    .bind(utilisateur_id)
    .bind(&adresse)
    .bind(fournisseur)
    .bind(&cfg.host)
    .bind(cfg.port as i32)
    .bind(identifiant)
    .bind(secret)
    .fetch_optional(pool)
    .await?;
    id.map(|(id,)| id)
        .ok_or_else(|| anyhow::anyhow!("cette adresse est déjà rattachée à un autre compte"))
}

/// Reprend la Gmail configurée dans .env (première version de l'appli) et l'enregistre en base
/// avec ses identifiants chiffrés, si ce n'est pas déjà fait. Sans effet si .env n'en a pas.
pub async fn importer_depuis_env(pool: &PgPool) -> Result<()> {
    let (Ok(utilisateur), Ok(user), Ok(mdp)) =
        (std::env::var("UTILISATEUR"), std::env::var("GMAIL_USER"), std::env::var("GMAIL_APP_PASSWORD"))
    else {
        return Ok(());
    };
    let deja: Option<(bool,)> = sqlx::query_as("SELECT secret_chiffre IS NOT NULL FROM boite_mail WHERE adresse = $1")
        .bind(user.trim().to_lowercase())
        .fetch_optional(pool)
        .await?;
    if deja.is_some_and(|(d,)| d) {
        return Ok(());
    }
    let (utilisateur_id,): (i64,) = sqlx::query_as(
        "INSERT INTO utilisateur (identifiant) VALUES ($1)
         ON CONFLICT (identifiant) DO UPDATE SET identifiant = EXCLUDED.identifiant
         RETURNING id",
    )
    .bind(utilisateur.trim())
    .fetch_one(pool)
    .await?;
    let cfg = ImapConfig {
        host: std::env::var("IMAP_HOST").unwrap_or_else(|_| "imap.gmail.com".into()),
        port: 993,
        user: user.trim().to_lowercase(),
        password: mdp.replace(' ', ""),
    };
    enregistrer_boite(pool, utilisateur_id, &user, "gmail", &cfg).await?;
    eprintln!("Boîte {user} reprise depuis .env (identifiants désormais chiffrés en base).");
    Ok(())
}

/// Vérifie que les identifiants permettent d'ouvrir la boîte de réception, sans rien lire.
pub async fn tester_connexion(cfg: &ImapConfig) -> Result<()> {
    Dossier::open(cfg, "INBOX").await?.close().await;
    Ok(())
}

pub async fn noter_erreur(pool: &PgPool, boite_id: i64, erreur: Option<&str>) -> Result<()> {
    sqlx::query("UPDATE boite_mail SET derniere_erreur = $2 WHERE id = $1")
        .bind(boite_id)
        .bind(erreur)
        .execute(pool)
        .await?;
    Ok(())
}

/// Récupère les nouveaux mails (et les Correspondants) de toutes les Boîtes mail configurées.
/// Une boîte en échec n'empêche pas les autres. Renvoie le nombre de nouveaux mails et les
/// adresses en échec.
pub async fn recuperer_tout(pool: &PgPool) -> Result<(usize, Vec<String>)> {
    importer_depuis_env(pool).await?;
    let mut nouveaux = 0;
    let mut echecs = Vec::new();
    for b in boites_configurees(pool, None).await? {
        let resultat = async {
            let cfg = b.imap.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?;
            let r = sync_boite(pool, &b.boite, cfg).await?;
            sync_envoyes(pool, &b.boite, cfg).await?;
            anyhow::Ok(r.nouveaux)
        }
        .await;
        match resultat {
            Ok(n) => {
                nouveaux += n;
                noter_erreur(pool, b.boite.id, None).await?;
            }
            Err(e) => {
                eprintln!("{} : {e:#}", b.adresse);
                if imap_source::est_refus_identifiants(&e) {
                    // Plus aucune tentative tant que le mot de passe n'est pas ressaisi.
                    sqlx::query("UPDATE boite_mail SET identifiants_refuses = true WHERE id = $1")
                        .bind(b.boite.id)
                        .execute(pool)
                        .await?;
                    noter_erreur(pool, b.boite.id, Some("Mot de passe refusé par le serveur : boîte mise de côté jusqu'à ce que tu le ressaisisses.")).await?;
                } else {
                    noter_erreur(pool, b.boite.id, Some(&format!("{e:#}"))).await?;
                }
                echecs.push(b.adresse);
            }
        }
    }
    Ok((nouveaux, echecs))
}

pub struct Rapport {
    pub nouveaux: usize,
    pub illisibles: usize,
}

pub async fn sync_boite(pool: &PgPool, boite: &BoiteMail, cfg: &ImapConfig) -> Result<Rapport> {
    eprintln!("Synchro de {}…", cfg.user);
    let mut inbox = Dossier::open(cfg, "INBOX").await?;
    let uid_validity = inbox.uid_validity as i64;

    // Si l'UIDVALIDITY a changé, les anciens UID ne veulent plus rien dire : on repart de zéro.
    let after = if boite.uid_validity == Some(uid_validity) { boite.dernier_uid } else { 0 };
    let uids = inbox.uids_after(after as u32).await?;
    eprintln!("{} mails à récupérer (après l'UID {after}).", uids.len());

    let seuil_recent = Utc::now() - Duration::days(30);
    let mut rapport = Rapport { nouveaux: 0, illisibles: 0 };
    let mut max_uid = after;

    for (i, chunk) in uids.chunks(BATCH).enumerate() {
        let raws = inbox.fetch(chunk).await?;
        let mut tx = pool.begin().await?;

        for raw in &raws {
            max_uid = max_uid.max(raw.uid as i64);
            let Some(m) = mail::parse(&raw.raw) else {
                rapport.illisibles += 1;
                continue;
            };
            // Les invitations d'agenda envoyées par l'appli ne s'affichent pas dans la boîte.
            if m.de_l_appli {
                continue;
            }
            let inserted: Option<(i64,)> = sqlx::query_as(
                "INSERT INTO mail (boite_mail_id, uid_validity, uid, message_id, expediteur_nom,
                                   expediteur_adresse, objet, date_envoi, corps_texte, signal_masse, corps_html, lu)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
                 ON CONFLICT DO NOTHING
                 RETURNING id",
            )
            .bind(boite.id)
            .bind(uid_validity)
            .bind(raw.uid as i64)
            .bind(&m.message_id)
            .bind(&m.from_name)
            .bind(&m.from_address)
            .bind(&m.subject)
            .bind(m.sent_at)
            // PostgreSQL refuse le caractère NUL dans un TEXT.
            .bind(m.body.replace('\0', ""))
            .bind(m.signals.is_bulk())
            .bind(&m.html)
            .bind(raw.lu)
            .fetch_optional(&mut *tx)
            .await
            .with_context(|| format!("insertion du mail uid {}", raw.uid))?;

            if let Some((mail_id,)) = inserted {
                let recent = m.sent_at.is_none_or(|d| d >= seuil_recent);
                sqlx::query(
                    "INSERT INTO tache_ia (type, mail_id, priorite) VALUES ('tri', $1, $2)
                     ON CONFLICT DO NOTHING",
                )
                .bind(mail_id)
                .bind(if recent { PRIORITE_RECENT } else { PRIORITE_HISTORIQUE })
                .execute(&mut *tx)
                .await?;
                rapport.nouveaux += 1;
            }
        }

        tx.commit().await?;

        eprintln!("  lot {} : {} mails enregistrés au total", i + 1, rapport.nouveaux);
    }

    // Les UIDs sont récupérés du plus récent au plus ancien : le curseur n'avance qu'une fois
    // la synchro complète, sinon un arrêt en route ferait sauter les anciens mails pour toujours.
    // Relancer après un arrêt est sans danger : les mails déjà enregistrés sont ignorés.
    sqlx::query(
        "UPDATE boite_mail SET uid_validity = $2, dernier_uid = $3, synchro_le = now()
         WHERE id = $1",
    )
    .bind(boite.id)
    .bind(uid_validity)
    .bind(max_uid)
    .execute(pool)
    .await?;

    // État « lu » repris du fournisseur pour tous les mails de la boîte, sauf ceux que
    // l'Utilisateur a lui-même marqués lus ou non lus dans l'appli.
    let lus: Vec<i64> = inbox.uids_lus().await?.into_iter().map(i64::from).collect();
    sqlx::query(
        "UPDATE mail SET lu = (uid = ANY($3))
         WHERE boite_mail_id = $1 AND uid_validity = $2 AND dossier = 'INBOX' AND NOT lu_force
           AND lu IS DISTINCT FROM (uid = ANY($3))",
    )
    .bind(boite.id)
    .bind(uid_validity)
    .bind(&lus)
    .execute(pool)
    .await?;

    inbox.close().await;
    Ok(rapport)
}

/// Met à jour les Correspondants à partir du dossier des mails envoyés (en-têtes seulement).
/// Renvoie le nombre de mails envoyés lus.
pub async fn sync_envoyes(pool: &PgPool, boite: &BoiteMail, cfg: &ImapConfig) -> Result<usize> {
    let Some(nom) = imap_source::dossier_envoyes(cfg).await? else {
        eprintln!("Aucun dossier marqué \\Sent sur cette boîte : Correspondants non mis à jour.");
        return Ok(0);
    };
    let mut dossier = Dossier::open(cfg, &nom).await?;
    let uid_validity = dossier.uid_validity as i64;
    let after = if boite.envoyes_uid_validity == Some(uid_validity) { boite.envoyes_dernier_uid } else { 0 };
    let mut uids = dossier.uids_after(after as u32).await?;
    // Ici l'ordre n'a pas d'importance pour l'Utilisateur : on avance du plus ancien au plus
    // récent, curseur compris dans chaque transaction, pour ne jamais compter un envoi deux fois.
    uids.reverse();
    eprintln!("{} mails envoyés à lire dans « {nom} ».", uids.len());

    let mut lus = 0;
    for chunk in uids.chunks(500) {
        let raws = dossier.fetch_headers(chunk).await?;
        let mut tx = pool.begin().await?;
        for raw in &raws {
            for adresse in mail::destinataires(&raw.raw) {
                sqlx::query(
                    "INSERT INTO correspondant (utilisateur_id, adresse) VALUES ($1, $2)
                     ON CONFLICT (utilisateur_id, adresse) DO UPDATE SET envois = correspondant.envois + 1",
                )
                .bind(boite.utilisateur_id)
                .bind(&adresse)
                .execute(&mut *tx)
                .await?;
            }
        }
        lus += raws.len();
        let max_uid = chunk.iter().copied().max().unwrap_or(0) as i64;
        sqlx::query(
            "UPDATE boite_mail SET envoyes_dossier = $2, envoyes_uid_validity = $3, envoyes_dernier_uid = $4
             WHERE id = $1",
        )
        .bind(boite.id)
        .bind(&nom)
        .bind(uid_validity)
        .bind(max_uid)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    dossier.close().await;
    Ok(lus)
}

/// Recharge le texte des mails déjà enregistrés (après un changement de l'extraction),
/// sans toucher aux Catégories ni aux Corrections. Renvoie le nombre de mails mis à jour.
pub async fn rafraichir_corps(pool: &PgPool, boite: &BoiteMail, cfg: &ImapConfig) -> Result<u64> {
    let mut inbox = Dossier::open(cfg, "INBOX").await?;
    let uid_validity = inbox.uid_validity as i64;
    let uids: Vec<(i64,)> =
        sqlx::query_as("SELECT uid FROM mail WHERE boite_mail_id = $1 AND uid_validity = $2 AND dossier = 'INBOX'")
            .bind(boite.id)
            .bind(uid_validity)
            .fetch_all(pool)
            .await?;
    let uids: Vec<u32> = uids.into_iter().map(|(u,)| u as u32).collect();
    let mut maj = 0;
    for chunk in uids.chunks(BATCH) {
        for raw in inbox.fetch(chunk).await? {
            let Some(m) = mail::parse(&raw.raw) else { continue };
            maj += sqlx::query(
                "UPDATE mail SET corps_texte = $4, corps_html = $5
                 WHERE boite_mail_id = $1 AND uid_validity = $2 AND uid = $3 AND dossier = 'INBOX'",
            )
            .bind(boite.id)
            .bind(uid_validity)
            .bind(raw.uid as i64)
            .bind(m.body.replace('\0', ""))
            .bind(&m.html)
            .execute(pool)
            .await?
            .rows_affected();
        }
    }
    inbox.close().await;
    Ok(maj)
}
