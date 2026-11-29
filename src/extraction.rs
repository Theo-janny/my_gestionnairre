//! Extraction des Tâches et Rendez-vous d'un mail par le LLM de la Machine IA (Ollama).
//! Tout se passe en local : le contenu des mails ne sort pas de la maison.
//!
//! Le modèle répond en JSON contraint ; tout est revérifié ici (dates valides, pas de
//! rendez-vous passé, pas de doublon) avant d'être enregistré.

use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;

use crate::classifier::Unreachable;
use crate::mail::Mail;

const EXTRAIT_MAX: usize = 4000;

const CONSIGNES: &str = "Tu aides une personne à ne rien oublier. À partir d'un mail qu'elle a reçu, relève :
- rendez_vous : les événements à une date précise auxquels ELLE doit être présente ou qui la concernent directement : rendez-vous, état des lieux, visite, entretien, réunion, examen, consultation médicale, réservation, voyage (vol, train), livraison avec un créneau horaire.
- taches : les actions concrètes qu'ELLE doit faire : payer, répondre, envoyer ou signer un document, récupérer un colis, résilier, prendre rendez-vous. Avec l'échéance si le mail en donne une.
Règles :
- Une livraison avec une date prévue mais sans créneau horaire est une tâche « Livraison : <quoi> » avec cette date comme échéance.
- N'invente rien. Un mail sans rendez-vous ni tâche donne deux listes vides : c'est le cas le plus fréquent.
- Ignore les publicités, newsletters, offres commerciales, alertes de sécurité automatiques et codes de vérification.
- Les dates relatives (« vendredi », « demain », « la semaine prochaine ») se calculent à partir de la date de réception du mail.
- Dates au format AAAA-MM-JJ, ou AAAA-MM-JJTHH:MM quand l'heure est connue (heure de Paris). Chaîne vide si inconnue.
- Titres courts et précis, en français, moins de 80 caractères (ex. « État des lieux de sortie – appartement »).";

#[derive(Debug, Deserialize)]
pub struct TacheBrute {
    pub titre: String,
    #[serde(default)]
    pub echeance: String,
}

#[derive(Debug, Deserialize)]
pub struct RendezVousBrut {
    pub titre: String,
    pub debut: String,
    #[serde(default)]
    pub fin: String,
    #[serde(default)]
    pub lieu: String,
}

#[derive(Debug, Deserialize)]
pub struct Extrait {
    #[serde(default)]
    pub taches: Vec<TacheBrute>,
    #[serde(default)]
    pub rendez_vous: Vec<RendezVousBrut>,
}

pub struct Extracteur {
    http: reqwest::Client,
    url: String,
    model: String,
}

const JOURS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const MOIS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre",
    "décembre",
];

/// « samedi 21 novembre 2026 à 15:20 » : le modèle a besoin du jour de la semaine pour « vendredi ».
fn date_en_toutes_lettres(d: DateTime<Utc>) -> String {
    let l = d.with_timezone(&Paris);
    format!(
        "{} {} {} {} à {}",
        JOURS[l.weekday().num_days_from_monday() as usize],
        l.day(),
        MOIS[l.month0() as usize],
        l.year(),
        l.format("%H:%M")
    )
}

impl Extracteur {
    pub fn new(url: String, model: String) -> Self {
        Self { http: crate::classifier::client_ollama(), url, model }
    }

    pub async fn extraire(&self, mail: &Mail, recu_le: Option<DateTime<Utc>>) -> Result<Extrait> {
        let corps: String = mail.body.chars().take(EXTRAIT_MAX).collect();
        let recu = recu_le.map(date_en_toutes_lettres).unwrap_or_else(|| "inconnue".into());
        let demande = format!(
            "Date de réception du mail : {recu} (heure de Paris)\nDe : {}\nObjet : {}\n\n{}",
            mail.from_display(),
            mail.subject,
            corps
        );
        let schema = json!({
            "type": "object",
            "properties": {
                "rendez_vous": { "type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "titre": { "type": "string" }, "debut": { "type": "string" },
                        "fin": { "type": "string" }, "lieu": { "type": "string" }
                    },
                    "required": ["titre", "debut", "fin", "lieu"]
                }},
                "taches": { "type": "array", "items": {
                    "type": "object",
                    "properties": { "titre": { "type": "string" }, "echeance": { "type": "string" } },
                    "required": ["titre", "echeance"]
                }}
            },
            "required": ["rendez_vous", "taches"]
        });

        let resp = self
            .http
            .post(format!("{}/api/chat", self.url))
            .json(&json!({
                "model": self.model,
                "stream": false,
                "think": false,
                "format": schema,
                "options": { "temperature": 0, "num_predict": 800 },
                "messages": [
                    { "role": "system", "content": CONSIGNES },
                    { "role": "user", "content": demande }
                ]
            }))
            .send()
            .await
            .map_err(|e| Unreachable(e.to_string()))?
            .error_for_status()?;
        let resp: serde_json::Value = resp.json().await?;
        let contenu = resp["message"]["content"].as_str().context("réponse Ollama sans contenu")?;
        serde_json::from_str(contenu).with_context(|| format!("JSON invalide du modèle : {contenu}"))
    }
}

/// Un instant en heure de Paris, ou une journée entière.
#[derive(Debug, PartialEq)]
pub enum Quand {
    Heure(DateTime<Utc>),
    Journee(NaiveDate),
}

pub fn lire_quand(s: &str) -> Option<Quand> {
    let s = s.trim();
    if let Ok(dt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M"))
    {
        return Paris.from_local_datetime(&dt).earliest().map(|d| Quand::Heure(d.with_timezone(&Utc)));
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(Quand::Journee)
}

fn debut_utc(q: &Quand) -> DateTime<Utc> {
    match q {
        Quand::Heure(d) => *d,
        Quand::Journee(j) => Paris
            .from_local_datetime(&j.and_hms_opt(0, 0, 0).expect("minuit"))
            .earliest()
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(Utc::now),
    }
}

fn nettoyer_titre(t: &str) -> Option<String> {
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(120).collect();
    (!t.is_empty()).then_some(t)
}

pub struct Bilan {
    pub taches: u64,
    pub rendez_vous: u64,
}

/// Enregistre ce qui a été extrait, après vérification : pas de rendez-vous passé, pas
/// d'échéance dépassée depuis plus d'une semaine, pas de doublon.
pub async fn enregistrer(pool: &PgPool, utilisateur_id: i64, mail_id: i64, e: &Extrait) -> Result<Bilan> {
    let maintenant = Utc::now();
    let aujourdhui = maintenant.with_timezone(&Paris).date_naive();
    let mut bilan = Bilan { taches: 0, rendez_vous: 0 };

    for t in &e.taches {
        let Some(titre) = nettoyer_titre(&t.titre) else { continue };
        let echeance = match lire_quand(&t.echeance) {
            Some(Quand::Journee(j)) => Some(j),
            Some(Quand::Heure(d)) => Some(d.with_timezone(&Paris).date_naive()),
            None => None,
        };
        if echeance.is_some_and(|j| j < aujourdhui - Duration::days(7)) {
            continue;
        }
        bilan.taches += sqlx::query(
            "INSERT INTO tache (utilisateur_id, mail_id, titre, echeance, origine)
             SELECT $1, $2, $3, $4, 'ia'
             WHERE NOT EXISTS (SELECT 1 FROM tache WHERE utilisateur_id = $1 AND NOT faite AND lower(titre) = lower($3))",
        )
        .bind(utilisateur_id)
        .bind(mail_id)
        .bind(&titre)
        .bind(echeance)
        .execute(pool)
        .await?
        .rows_affected();
    }

    for r in &e.rendez_vous {
        let Some(titre) = nettoyer_titre(&r.titre) else { continue };
        let Some(quand) = lire_quand(&r.debut) else { continue };
        let journee = matches!(quand, Quand::Journee(_));
        let debut = debut_utc(&quand);
        // Un rendez-vous déjà passé ne sert à rien dans l'agenda.
        let limite = if journee { maintenant - Duration::days(1) } else { maintenant };
        if debut < limite {
            continue;
        }
        let fin = match lire_quand(&r.fin) {
            Some(Quand::Heure(f)) if !journee && f > debut => Some(f),
            _ => None,
        };
        let lieu = nettoyer_titre(&r.lieu);
        let mut octets = [0u8; 12];
        rand::fill(&mut octets[..]);
        let uid: String = octets.iter().map(|b| format!("{b:02x}")).collect::<String>() + "@gestionnaire-mails";
        // Un même rendez-vous revient souvent dans plusieurs mails d'un échange, avec un titre un peu
        // différent : deux rendez-vous au même instant exact sont considérés identiques (y compris
        // un rendez-vous déjà ignoré : l'Utilisateur a déjà répondu).
        bilan.rendez_vous += sqlx::query(
            "INSERT INTO rendez_vous (utilisateur_id, mail_id, titre, debut, fin, journee_entiere, lieu, uid_ics)
             SELECT $1, $2, $3, $4, $5, $6, $7, $8
             WHERE NOT EXISTS (SELECT 1 FROM rendez_vous WHERE utilisateur_id = $1 AND debut = $4)",
        )
        .bind(utilisateur_id)
        .bind(mail_id)
        .bind(&titre)
        .bind(debut)
        .bind(fin)
        .bind(journee)
        .bind(lieu)
        .bind(uid)
        .execute(pool)
        .await?
        .rows_affected();
    }
    Ok(bilan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_dates_du_modele() {
        // 27/11/2026 10:00 à Paris = 09:00 UTC (hiver).
        assert_eq!(
            lire_quand("2026-11-27T10:00"),
            Some(Quand::Heure(Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap()))
        );
        assert_eq!(lire_quand("2026-11-27"), Some(Quand::Journee(NaiveDate::from_ymd_opt(2026, 11, 27).unwrap())));
        assert_eq!(lire_quand(""), None);
        assert_eq!(lire_quand("vendredi"), None);
    }

    #[test]
    fn date_de_reception_avec_le_jour() {
        let d = Utc.with_ymd_and_hms(2026, 11, 21, 14, 20, 0).unwrap();
        assert_eq!(date_en_toutes_lettres(d), "samedi 21 novembre 2026 à 15:20");
    }

    #[test]
    fn json_du_modele() {
        let e: Extrait = serde_json::from_str(
            r#"{"rendez_vous":[{"titre":"État des lieux","debut":"2026-11-27T10:00","fin":"","lieu":"Paris"}],"taches":[]}"#,
        )
        .unwrap();
        assert_eq!(e.rendez_vous.len(), 1);
        assert!(e.taches.is_empty());
    }
}
