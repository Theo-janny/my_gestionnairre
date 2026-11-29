//! Ce que l'on sait d'un mail avant de le trier : son expéditeur est-il un Correspondant,
//! et quelles Corrections l'Utilisateur a-t-il déjà faites sur des mails de cet expéditeur ?

use anyhow::Result;
use sqlx::PgPool;

pub struct Exemple {
    pub expediteur: String,
    pub objet: String,
    pub extrait: String,
    pub categorie: String,
}

#[derive(Default)]
pub struct Contexte {
    pub correspondant: bool,
    pub exemples: Vec<Exemple>,
}

const MAX_EXEMPLES: i64 = 3;

/// Seules les Corrections de mails *antérieurs* sont utilisées, pour que l'évaluation
/// reproduise ce que le tri aurait su au moment où le mail est arrivé.
pub async fn charger(pool: &PgPool, mail_id: i64) -> Result<Contexte> {
    let correspondant: (bool,) = sqlx::query_as(
        "SELECT EXISTS (
             SELECT 1 FROM mail m
             JOIN boite_mail b ON b.id = m.boite_mail_id
             JOIN correspondant c ON c.utilisateur_id = b.utilisateur_id
                                 AND c.adresse = lower(m.expediteur_adresse)
             WHERE m.id = $1)",
    )
    .bind(mail_id)
    .fetch_one(pool)
    .await?;

    let lignes: Vec<(Option<String>, String, String, String)> = sqlx::query_as(
        "SELECT coalesce(e.expediteur_nom || ' <' || e.expediteur_adresse || '>', e.expediteur_adresse),
                e.objet, left(e.corps_texte, 300), c.categorie
         FROM mail m
         JOIN boite_mail b  ON b.id = m.boite_mail_id
         JOIN boite_mail be ON be.utilisateur_id = b.utilisateur_id
         JOIN mail e        ON e.boite_mail_id = be.id
                           AND lower(e.expediteur_adresse) = lower(m.expediteur_adresse)
                           AND e.date_envoi < m.date_envoi
         JOIN correction c  ON c.mail_id = e.id
         WHERE m.id = $1
         ORDER BY e.date_envoi DESC
         LIMIT $2",
    )
    .bind(mail_id)
    .bind(MAX_EXEMPLES)
    .fetch_all(pool)
    .await?;

    Ok(Contexte {
        correspondant: correspondant.0,
        exemples: lignes
            .into_iter()
            .map(|(expediteur, objet, extrait, categorie)| Exemple {
                expediteur: expediteur.unwrap_or_default(),
                objet,
                extrait,
                categorie,
            })
            .collect(),
    })
}
