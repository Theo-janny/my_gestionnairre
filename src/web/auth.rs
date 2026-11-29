//! Connexion des Utilisateurs : mots de passe argon2, sessions en base, cookie HttpOnly + SameSite=Strict.
//! SameSite=Strict suffit à bloquer les requêtes forgées depuis un autre site : l'interface
//! n'est accessible que depuis le réseau local ou Tailscale. En production (HTTPS via
//! `tailscale serve`), `COOKIE_SECURE=true` ajoute l'attribut Secure.

use anyhow::{Result, anyhow};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    extract::{FromRef, FromRequestParts},
    http::{HeaderMap, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

pub const COOKIE: &str = "session";
const DUREE_SESSION_JOURS: i32 = 30;

/// Attributs communs du cookie de session ; `Secure` si `COOKIE_SECURE=true` (interface en HTTPS).
fn attributs() -> &'static str {
    static A: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let secure = std::env::var("COOKIE_SECURE").is_ok_and(|v| matches!(v.trim(), "true" | "1"));
        if secure { "Path=/; HttpOnly; SameSite=Strict; Secure" } else { "Path=/; HttpOnly; SameSite=Strict" }
    })
}
pub const LONGUEUR_MIN_MDP: usize = 10;

pub fn hacher(mot_de_passe: &str) -> Result<String> {
    Ok(Argon2::default()
        .hash_password(mot_de_passe.as_bytes())
        .map_err(|e| anyhow!("hachage du mot de passe : {e}"))?
        .to_string())
}

pub fn verifier(mot_de_passe: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(mot_de_passe.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

/// Hash factice vérifié quand l'identifiant n'existe pas, pour que la réponse prenne le même
/// temps et ne révèle pas quels identifiants existent.
pub fn hash_factice() -> &'static str {
    static H: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    H.get_or_init(|| hacher("mot de passe factice").expect("hachage factice"))
}

/// Mot de passe provisoire lisible (sans 0/O ni 1/l/I).
pub fn mot_de_passe_provisoire() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut octets = [0u8; 16];
    rand::fill(&mut octets[..]);
    octets.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

fn sha256(jeton: &str) -> Vec<u8> {
    Sha256::digest(jeton.as_bytes()).to_vec()
}

/// Crée une session et renvoie la valeur du cookie à poser.
pub async fn ouvrir_session(pool: &PgPool, utilisateur_id: i64) -> Result<String> {
    let mut octets = [0u8; 32];
    rand::fill(&mut octets[..]);
    let jeton: String = octets.iter().map(|b| format!("{b:02x}")).collect();
    sqlx::query(
        "INSERT INTO session (jeton_sha256, utilisateur_id, expire_le)
         VALUES ($1, $2, now() + make_interval(days => $3))",
    )
    .bind(sha256(&jeton))
    .bind(utilisateur_id)
    .bind(DUREE_SESSION_JOURS)
    .execute(pool)
    .await?;
    Ok(format!(
        "{COOKIE}={jeton}; {}; Max-Age={}",
        attributs(),
        DUREE_SESSION_JOURS * 86400
    ))
}

pub fn cookie_efface() -> String {
    format!("{COOKIE}=; {}; Max-Age=0", attributs())
}

pub fn jeton_du_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
}

pub async fn fermer_session(pool: &PgPool, jeton: &str) -> Result<()> {
    sqlx::query("DELETE FROM session WHERE jeton_sha256 = $1")
        .bind(sha256(jeton))
        .execute(pool)
        .await?;
    Ok(())
}

/// L'Utilisateur connecté. Toute page qui prend ce paramètre exige une session valide,
/// et un mot de passe définitif (sinon redirection vers le changement de mot de passe).
pub struct Connecte {
    pub id: i64,
    pub identifiant: String,
}

/// Comme [`Connecte`], mais accepte un mot de passe encore provisoire.
pub struct ConnecteProvisoire(pub Connecte);

async fn session(parts: &Parts, pool: &PgPool) -> Result<(Connecte, bool), Response> {
    let vers_connexion = || Redirect::to("/connexion").into_response();
    let jeton = jeton_du_cookie(&parts.headers).ok_or_else(vers_connexion)?;
    let ligne: Option<(i64, String, bool)> = sqlx::query_as(
        "SELECT u.id, u.identifiant, u.doit_changer_mdp FROM session s
         JOIN utilisateur u ON u.id = s.utilisateur_id
         WHERE s.jeton_sha256 = $1 AND s.expire_le > now()",
    )
    .bind(sha256(&jeton))
    .fetch_optional(pool)
    .await
    .map_err(|_| vers_connexion())?;
    let (id, identifiant, doit_changer) = ligne.ok_or_else(vers_connexion)?;
    Ok((Connecte { id, identifiant }, doit_changer))
}

impl<S> FromRequestParts<S> for Connecte
where
    PgPool: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let (c, doit_changer) = session(parts, &PgPool::from_ref(state)).await?;
        if doit_changer {
            return Err(Redirect::to("/mot-de-passe").into_response());
        }
        Ok(c)
    }
}

impl<S> FromRequestParts<S> for ConnecteProvisoire
where
    PgPool: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(ConnecteProvisoire(session(parts, &PgPool::from_ref(state)).await?.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hache_et_verifie() {
        let h = hacher("un mot de passe solide").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verifier("un mot de passe solide", &h));
        assert!(!verifier("un autre", &h));
        assert!(!verifier("x", "pas un hash"));
    }

    #[test]
    fn provisoire_lisible() {
        let p = mot_de_passe_provisoire();
        assert_eq!(p.len(), 16);
        assert!(!p.contains(['0', 'O', '1', 'l', 'I']));
    }

    #[test]
    fn lit_le_cookie_de_session() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "autre=1; session=abc123; x=y".parse().unwrap());
        assert_eq!(jeton_du_cookie(&h).as_deref(), Some("abc123"));
    }
}
