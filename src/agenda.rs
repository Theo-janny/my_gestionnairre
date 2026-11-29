//! Envoi d'un Rendez-vous accepté vers Google Agenda.
//! Si l'Utilisateur a connecté Google Agenda, l'événement est créé directement par l'API
//! (voir `google`). Sinon, repli : une invitation de calendrier (iCalendar, RFC 5545/6047) est
//! envoyée par mail à l'Adresse principale, depuis elle-même, qu'il faut accepter dans Gmail.

use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Europe::Paris;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{
        MultiPart, SinglePart,
        header::{ContentType, HeaderName, HeaderValue},
    },
    transport::smtp::authentication::Credentials,
};
use sqlx::PgPool;

use crate::{google, sync};

/// En-tête posé sur les mails envoyés par l'appli : la Synchro les reconnaît et ne les
/// affiche pas dans la boîte de réception.
pub const ENTETE_APPLI: &str = "X-Gestionnaire-Mails";

/// Échappement des valeurs texte iCalendar.
fn echapper(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n").replace('\r', "")
}

/// Repli des lignes à 75 octets maximum, sans couper un caractère.
fn replier(ligne: &str) -> String {
    let mut sortie = String::new();
    let mut longueur = 0;
    for c in ligne.chars() {
        let n = c.len_utf8();
        if longueur + n > 75 {
            sortie.push_str("\r\n ");
            longueur = 1;
        }
        sortie.push(c);
        longueur += n;
    }
    sortie
}

fn horodatage(d: DateTime<Utc>) -> String {
    d.format("%Y%m%dT%H%M%SZ").to_string()
}

pub struct Invitation<'a> {
    pub uid: &'a str,
    pub titre: &'a str,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
    pub journee_entiere: bool,
    pub lieu: Option<&'a str>,
    pub description: &'a str,
    pub adresse: &'a str,
}

pub fn ics(inv: &Invitation) -> String {
    let (dtstart, dtend) = if inv.journee_entiere {
        let jour = inv.debut.with_timezone(&Paris).date_naive();
        (
            format!("DTSTART;VALUE=DATE:{}", jour.format("%Y%m%d")),
            format!("DTEND;VALUE=DATE:{}", (jour + Duration::days(1)).format("%Y%m%d")),
        )
    } else {
        let fin = inv.fin.unwrap_or(inv.debut + Duration::hours(1));
        (format!("DTSTART:{}", horodatage(inv.debut)), format!("DTEND:{}", horodatage(fin)))
    };
    let mut lignes = vec![
        "BEGIN:VCALENDAR".to_string(),
        "PRODID:-//Gestionnaire de mails//FR".into(),
        "VERSION:2.0".into(),
        "CALSCALE:GREGORIAN".into(),
        "METHOD:REQUEST".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{}", inv.uid),
        format!("DTSTAMP:{}", horodatage(Utc::now())),
        "SEQUENCE:0".into(),
        dtstart,
        dtend,
        format!("SUMMARY:{}", echapper(inv.titre)),
        format!("DESCRIPTION:{}", echapper(inv.description)),
        // Organisateur fictif : l'invitation est reçue comme venant de l'extérieur, ce qui est
        // ce que Gmail sait ajouter à l'agenda. Personne ne recevra de réponse.
        "ORGANIZER;CN=Gestionnaire de mails:mailto:agenda@gestionnaire-mails.invalid".into(),
        format!("ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED;RSVP=FALSE:mailto:{}", inv.adresse),
        "STATUS:CONFIRMED".into(),
        "TRANSP:OPAQUE".into(),
    ];
    if let Some(l) = inv.lieu {
        lignes.push(format!("LOCATION:{}", echapper(l)));
    }
    lignes.extend(["END:VEVENT".to_string(), "END:VCALENDAR".into()]);
    lignes.iter().map(|l| replier(l)).collect::<Vec<_>>().join("\r\n") + "\r\n"
}

type LigneRdv = (String, String, DateTime<Utc>, Option<DateTime<Utc>>, bool, Option<String>, Option<String>, Option<String>);

/// Ce qu'est devenu un Rendez-vous accepté.
pub enum Envoi {
    /// Créé dans Google Agenda ; lien vers l'événement.
    Agenda(String),
    /// Parti en invitation par mail (Google Agenda non connecté).
    Invitation,
}

/// Envoie un Rendez-vous dans l'agenda de l'Utilisateur.
pub async fn envoyer(pool: &PgPool, utilisateur_id: i64, rdv_id: i64) -> Result<Envoi> {
    let (uid, titre, debut, fin, journee, lieu, objet, expediteur): LigneRdv = sqlx::query_as(
        "SELECT r.uid_ics, r.titre, r.debut, r.fin, r.journee_entiere, r.lieu, m.objet,
                coalesce(m.expediteur_nom, m.expediteur_adresse)
         FROM rendez_vous r LEFT JOIN mail m ON m.id = r.mail_id
         WHERE r.id = $1 AND r.utilisateur_id = $2",
    )
    .bind(rdv_id)
    .bind(utilisateur_id)
    .fetch_optional(pool)
    .await?
    .context("rendez-vous introuvable")?;

    let description = match (&objet, &expediteur) {
        (Some(o), Some(e)) => format!("Repéré par le Gestionnaire de mails dans le mail « {o} » de {e}."),
        _ => "Ajouté par le Gestionnaire de mails.".into(),
    };
    let evenement = google::Evenement {
        uid: &uid,
        titre: &titre,
        debut,
        fin,
        journee_entiere: journee,
        lieu: lieu.as_deref(),
        description: &description,
    };
    if let Some(lien) = google::creer_evenement(pool, utilisateur_id, &evenement).await? {
        return Ok(Envoi::Agenda(lien));
    }

    let (principale,): (Option<i64>,) = sqlx::query_as("SELECT boite_principale_id FROM utilisateur WHERE id = $1")
        .bind(utilisateur_id)
        .fetch_one(pool)
        .await?;
    let principale = principale.context("choisis d'abord ton adresse principale (page Boîtes mail)")?;
    let boite = sync::boites_configurees(pool, Some(utilisateur_id))
        .await?
        .into_iter()
        .find(|b| b.boite.id == principale)
        .context("l'adresse principale n'a pas de mot de passe enregistré")?;
    let imap = boite.imap.map_err(|e| anyhow!("{e:#}"))?;
    if imap.host != "imap.gmail.com" {
        bail!("l'adresse principale doit être une Gmail pour alimenter Google Agenda");
    }

    let calendrier = ics(&Invitation {
        uid: &uid,
        titre: &titre,
        debut,
        fin,
        journee_entiere: journee,
        lieu: lieu.as_deref(),
        description: &description,
        adresse: &boite.adresse,
    });
    let quand = if journee {
        debut.with_timezone(&Paris).format("%d/%m/%Y").to_string()
    } else {
        debut.with_timezone(&Paris).format("%d/%m/%Y à %H:%M").to_string()
    };

    let mut message = Message::builder()
        .from(boite.adresse.parse().context("adresse principale invalide")?)
        .to(boite.adresse.parse()?)
        .subject(format!("Agenda : {titre} – {quand}"))
        .multipart(
            MultiPart::alternative()
                .singlepart(SinglePart::plain(format!("{titre}\n{quand}\n\n{description}\n")))
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::parse("text/calendar; method=REQUEST; charset=UTF-8")?)
                        .body(calendrier),
                ),
        )?;
    message
        .headers_mut()
        .insert_raw(HeaderValue::new(HeaderName::new_from_ascii_str(ENTETE_APPLI), "agenda".into()));

    let transport = AsyncSmtpTransport::<Tokio1Executor>::relay("smtp.gmail.com")?
        .credentials(Credentials::new(imap.user.clone(), imap.password.clone()))
        .build();
    transport.send(message).await.context("envoi SMTP refusé par Gmail")?;
    Ok(Envoi::Invitation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn invitation_valide() {
        let debut = Utc.with_ymd_and_hms(2026, 11, 27, 9, 0, 0).unwrap();
        let s = ics(&Invitation {
            uid: "abc@gestionnaire-mails",
            titre: "État des lieux, sortie; appartement",
            debut,
            fin: None,
            journee_entiere: false,
            lieu: Some("12 rue X, Paris"),
            description: "Repéré dans un mail",
            adresse: "moi@gmail.com",
        });
        assert!(s.contains("METHOD:REQUEST\r\n"));
        assert!(s.contains("DTSTART:20261127T090000Z\r\n"));
        assert!(s.contains("DTEND:20261127T100000Z\r\n"));
        assert!(s.contains("SUMMARY:État des lieux\\, sortie\\; appartement"));
        assert!(s.contains("LOCATION:12 rue X\\, Paris"));
        assert!(s.lines().all(|l| l.len() <= 75), "lignes repliées à 75 octets");
    }

    #[test]
    fn journee_entiere() {
        let debut = Utc.with_ymd_and_hms(2026, 11, 26, 23, 0, 0).unwrap(); // 27/11 00:00 à Paris
        let s = ics(&Invitation {
            uid: "x",
            titre: "Livraison",
            debut,
            fin: None,
            journee_entiere: true,
            lieu: None,
            description: "",
            adresse: "moi@gmail.com",
        });
        assert!(s.contains("DTSTART;VALUE=DATE:20261127\r\n"));
        assert!(s.contains("DTEND;VALUE=DATE:20261128\r\n"));
    }

    #[test]
    fn repli_sans_couper_les_accents() {
        let long = format!("SUMMARY:{}", "é".repeat(60));
        let r = replier(&long);
        assert!(r.split("\r\n").all(|l| l.len() <= 75));
        assert_eq!(r.replace("\r\n ", ""), long);
    }
}
