//! Accès à Google Agenda par l'API officielle (OAuth 2.0, « application Web »).
//! L'Utilisateur autorise l'appli une seule fois ; on garde son jeton de renouvellement chiffré
//! et on crée les événements directement dans son agenda principal. Seule autorisation demandée :
//! gérer les événements (pas les mails, pas les contacts).

use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Europe::Paris;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::secret;

const AUTORISATION: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const JETON: &str = "https://oauth2.googleapis.com/token";
const REVOCATION: &str = "https://oauth2.googleapis.com/revoke";
const PROFIL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const EVENEMENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const PORTEE: &str = "openid email https://www.googleapis.com/auth/calendar.events";
const DUREE_DEMANDE_MIN: i32 = 15;

pub struct Config {
    pub client_id: String,
    client_secret: String,
    pub redirection: String,
}

impl Config {
    /// None tant que GOOGLE_CLIENT_ID / GOOGLE_CLIENT_SECRET ne sont pas dans .env.
    pub fn depuis_env() -> Option<Self> {
        let lire = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        Some(Self {
            client_id: lire("GOOGLE_CLIENT_ID")?,
            client_secret: lire("GOOGLE_CLIENT_SECRET")?,
            redirection: lire("GOOGLE_REDIRECT_URI").unwrap_or_else(|| "http://localhost:8080/google/retour".into()),
        })
    }
}

fn aleatoire_hex(n: usize) -> String {
    let mut octets = vec![0u8; n];
    rand::fill(&mut octets[..]);
    octets.iter().map(|b| format!("{b:02x}")).collect()
}

/// Données associées du chiffrement : le jeton d'un Utilisateur ne peut pas servir à un autre.
fn contexte_chiffrement(utilisateur_id: i64) -> String {
    format!("google-agenda:{utilisateur_id}")
}

/// Prépare une demande d'autorisation et renvoie l'adresse Google où envoyer l'Utilisateur.
pub async fn url_autorisation(pool: &PgPool, cfg: &Config, utilisateur_id: i64) -> Result<String> {
    let etat = aleatoire_hex(32);
    sqlx::query("DELETE FROM oauth_demande WHERE cree_le < now() - make_interval(mins => $1)")
        .bind(DUREE_DEMANDE_MIN)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO oauth_demande (etat, utilisateur_id) VALUES ($1, $2)")
        .bind(&etat)
        .bind(utilisateur_id)
        .execute(pool)
        .await?;
    let mut url = reqwest::Url::parse(AUTORISATION)?;
    url.query_pairs_mut()
        .append_pair("client_id", &cfg.client_id)
        .append_pair("redirect_uri", &cfg.redirection)
        .append_pair("response_type", "code")
        .append_pair("scope", PORTEE)
        // offline + consent : Google renvoie un jeton de renouvellement à chaque autorisation.
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("state", &etat);
    Ok(url.into())
}

#[derive(Deserialize)]
struct ReponseJeton {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct ErreurJeton {
    error: String,
}

async fn demander_jeton(params: &[(&str, &str)]) -> Result<ReponseJeton> {
    let resp = reqwest::Client::new().post(JETON).form(params).send().await.context("Google injoignable")?;
    if !resp.status().is_success() {
        let code = resp.json::<ErreurJeton>().await.map(|e| e.error).unwrap_or_else(|_| "inconnue".into());
        bail!("Google a refusé le jeton ({code})");
    }
    Ok(resp.json().await?)
}

/// Retour de Google après autorisation : échange le code contre les jetons et les enregistre.
/// Renvoie l'adresse du compte Google autorisé.
pub async fn terminer_autorisation(pool: &PgPool, cfg: &Config, etat: &str, code: &str) -> Result<String> {
    let (utilisateur_id,): (i64,) = sqlx::query_as(
        "DELETE FROM oauth_demande WHERE etat = $1 AND cree_le > now() - make_interval(mins => $2)
         RETURNING utilisateur_id",
    )
    .bind(etat)
    .bind(DUREE_DEMANDE_MIN)
    .fetch_optional(pool)
    .await?
    .context("demande d'autorisation inconnue ou expirée : recommence depuis la page Rendez-vous")?;

    let jetons = demander_jeton(&[
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", &cfg.client_id),
        ("client_secret", &cfg.client_secret),
        ("redirect_uri", &cfg.redirection),
    ])
    .await?;
    let renouvellement = jetons.refresh_token.context("Google n'a pas fourni de jeton de renouvellement")?;
    let compte = reqwest::Client::new()
        .get(PROFIL)
        .bearer_auth(&jetons.access_token)
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?["email"]
        .as_str()
        .map(str::to_string);

    let chiffre = secret::chiffrer(&contexte_chiffrement(utilisateur_id), &renouvellement)?;
    sqlx::query(
        "INSERT INTO agenda_google (utilisateur_id, jeton_chiffre, compte) VALUES ($1, $2, $3)
         ON CONFLICT (utilisateur_id) DO UPDATE
         SET jeton_chiffre = EXCLUDED.jeton_chiffre, compte = EXCLUDED.compte, connecte_le = now()",
    )
    .bind(utilisateur_id)
    .bind(chiffre)
    .bind(&compte)
    .execute(pool)
    .await?;
    Ok(compte.unwrap_or_else(|| "compte Google".into()))
}

/// Le compte Google connecté, s'il y en a un.
pub async fn compte_connecte(pool: &PgPool, utilisateur_id: i64) -> Result<Option<String>> {
    let ligne: Option<(Option<String>,)> =
        sqlx::query_as("SELECT compte FROM agenda_google WHERE utilisateur_id = $1")
            .bind(utilisateur_id)
            .fetch_optional(pool)
            .await?;
    Ok(ligne.map(|(c,)| c.unwrap_or_else(|| "compte Google".into())))
}

async fn jeton_renouvellement(pool: &PgPool, utilisateur_id: i64) -> Result<Option<String>> {
    let ligne: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT jeton_chiffre FROM agenda_google WHERE utilisateur_id = $1")
            .bind(utilisateur_id)
            .fetch_optional(pool)
            .await?;
    ligne.map(|(b,)| secret::dechiffrer(&contexte_chiffrement(utilisateur_id), &b)).transpose()
}

/// Révoque l'autorisation chez Google et l'oublie ici.
pub async fn deconnecter(pool: &PgPool, utilisateur_id: i64) -> Result<()> {
    if let Some(jeton) = jeton_renouvellement(pool, utilisateur_id).await? {
        // Même si Google ne répond pas, on oublie le jeton : il pourra être révoqué depuis
        // https://myaccount.google.com/permissions.
        let _ = reqwest::Client::new().post(REVOCATION).form(&[("token", jeton.as_str())]).send().await;
    }
    sqlx::query("DELETE FROM agenda_google WHERE utilisateur_id = $1").bind(utilisateur_id).execute(pool).await?;
    Ok(())
}

pub struct Evenement<'a> {
    pub uid: &'a str,
    pub titre: &'a str,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
    pub journee_entiere: bool,
    pub lieu: Option<&'a str>,
    pub description: &'a str,
}

/// Identifiant d'événement Google (base32hex : 0-9 et a-v), stable pour un Rendez-vous :
/// un second envoi du même Rendez-vous ne crée pas de doublon.
pub fn identifiant_evenement(uid: &str) -> String {
    let base: String = uid.split('@').next().unwrap_or(uid).chars().filter(|c| c.is_ascii_hexdigit()).collect();
    format!("gm{}", base.to_ascii_lowercase())
}

pub fn corps_evenement(e: &Evenement) -> Value {
    let (debut, fin) = if e.journee_entiere {
        let jour = e.debut.with_timezone(&Paris).date_naive();
        (
            json!({ "date": jour.format("%Y-%m-%d").to_string() }),
            json!({ "date": (jour + Duration::days(1)).format("%Y-%m-%d").to_string() }),
        )
    } else {
        let fin = e.fin.unwrap_or(e.debut + Duration::hours(1));
        let heure = |d: DateTime<Utc>| json!({ "dateTime": d.with_timezone(&Paris).to_rfc3339(), "timeZone": "Europe/Paris" });
        (heure(e.debut), heure(fin))
    };
    let mut corps = json!({
        "id": identifiant_evenement(e.uid),
        "summary": e.titre,
        "description": e.description,
        "start": debut,
        "end": fin,
    });
    if let Some(l) = e.lieu {
        corps["location"] = json!(l);
    }
    corps
}

/// Crée l'événement dans l'agenda principal du compte connecté et renvoie son lien.
/// Renvoie Ok(None) si l'Utilisateur n'a pas connecté Google Agenda.
pub async fn creer_evenement(pool: &PgPool, utilisateur_id: i64, e: &Evenement<'_>) -> Result<Option<String>> {
    let Some(renouvellement) = jeton_renouvellement(pool, utilisateur_id).await? else { return Ok(None) };
    let cfg = Config::depuis_env().context("GOOGLE_CLIENT_ID / GOOGLE_CLIENT_SECRET absents de .env")?;
    let acces = match demander_jeton(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", &renouvellement),
        ("client_id", &cfg.client_id),
        ("client_secret", &cfg.client_secret),
    ])
    .await
    {
        Ok(j) => j.access_token,
        Err(err) if err.to_string().contains("invalid_grant") => {
            // Autorisation retirée chez Google (ou expirée) : on l'oublie pour proposer de reconnecter.
            sqlx::query("DELETE FROM agenda_google WHERE utilisateur_id = $1").bind(utilisateur_id).execute(pool).await?;
            bail!("l'autorisation Google Agenda n'est plus valable : reconnecte Google Agenda");
        }
        Err(err) => return Err(err),
    };

    let http = reqwest::Client::new();
    let corps = corps_evenement(e);
    let resp = http.post(EVENEMENTS).bearer_auth(&acces).json(&corps).send().await.context("Google Agenda injoignable")?;
    let statut = resp.status();
    let reponse: Value = resp.json().await.unwrap_or(Value::Null);
    if statut.is_success() {
        return Ok(Some(reponse["htmlLink"].as_str().unwrap_or("https://calendar.google.com").to_string()));
    }
    if statut == reqwest::StatusCode::CONFLICT {
        // Déjà créé lors d'un envoi précédent : on récupère son lien.
        let id = corps["id"].as_str().unwrap_or_default();
        let existant: Value = http
            .get(format!("{EVENEMENTS}/{id}"))
            .bearer_auth(&acces)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        return Ok(Some(existant["htmlLink"].as_str().unwrap_or("https://calendar.google.com").to_string()));
    }
    let message = reponse["error"]["message"].as_str().unwrap_or("erreur inconnue");
    Err(anyhow!("Google Agenda a refusé l'événement ({statut}) : {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn identifiant_en_base32hex() {
        let id = identifiant_evenement("0a1b2c3d4e5f60718293a4b5@gestionnaire-mails");
        assert_eq!(id, "gm0a1b2c3d4e5f60718293a4b5");
        assert!(id.chars().all(|c| c.is_ascii_digit() || ('a'..='v').contains(&c)));
    }

    #[test]
    fn evenement_a_l_heure_de_paris() {
        let c = corps_evenement(&Evenement {
            uid: "ab@x",
            titre: "État des lieux",
            debut: Utc.with_ymd_and_hms(2026, 11, 27, 10, 0, 0).unwrap(),
            fin: None,
            journee_entiere: false,
            lieu: Some("Alfortville"),
            description: "",
        });
        assert_eq!(c["start"]["dateTime"], "2026-11-27T11:00:00+01:00");
        assert_eq!(c["end"]["dateTime"], "2026-11-27T12:00:00+01:00");
        assert_eq!(c["location"], "Alfortville");
    }

    #[test]
    fn evenement_sur_la_journee() {
        let c = corps_evenement(&Evenement {
            uid: "ab@x",
            titre: "Livraison",
            debut: Utc.with_ymd_and_hms(2026, 11, 26, 23, 0, 0).unwrap(),
            fin: None,
            journee_entiere: true,
            lieu: None,
            description: "",
        });
        assert_eq!(c["start"]["date"], "2026-11-27");
        assert_eq!(c["end"]["date"], "2026-11-28");
        assert!(c.get("location").is_none());
    }
}
