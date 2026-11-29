//! Réveil de la Machine IA par le service `reveil` du Serveur Hestia (réseau Docker `machine-ia`).
//!
//! - Du travail attend et la Machine IA est éteinte : `POST {REVEIL_URL}/reveil?appli=iris`. Le
//!   PC sera allumé à 03:00 (heure de Paris) ; au plus une demande toutes les 15 min.
//! - L'Utilisateur demande explicitement le tri tout de suite (après un avertissement dans
//!   l'interface) : `POST {REVEIL_URL}/reveil?appli=iris&maintenant=1`.
//!
//! Le PC s'éteint tout seul quand Qwen n'a plus rien à faire : Iris ne l'éteint jamais.
//! Sans `REVEIL_URL`, rien n'est demandé et le tri attend que le PC soit allumé à la main.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

const INTERVALLE_DEMANDE: Duration = Duration::from_secs(15 * 60);
const INTERVALLE_SURVEILLANCE: Duration = Duration::from_secs(60);

pub struct Reveil {
    url: Option<String>,
    http: reqwest::Client,
    derniere_demande: Mutex<Option<Instant>>,
    /// Dernier état connu de la Machine IA (Ollama répond), rafraîchi chaque minute par `surveiller`.
    machine_ia_allumee: AtomicBool,
}

impl Reveil {
    pub fn depuis_env() -> Self {
        let url = std::env::var("REVEIL_URL").ok().filter(|u| !u.trim().is_empty());
        Self::new(url.map(|u| u.trim_end_matches('/').to_string()))
    }

    pub fn new(url: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("client HTTP");
        Self { url, http, derniere_demande: Mutex::new(None), machine_ia_allumee: AtomicBool::new(true) }
    }

    /// Le service de réveil est configuré.
    pub fn actif(&self) -> bool {
        self.url.is_some()
    }

    pub fn machine_ia_allumee(&self) -> bool {
        self.machine_ia_allumee.load(Ordering::Relaxed)
    }

    pub fn noter_machine_ia(&self, allumee: bool) {
        self.machine_ia_allumee.store(allumee, Ordering::Relaxed);
    }

    /// Du travail attend : demande que le PC soit allumé la nuit. Un échec est journalisé, sans plus.
    pub async fn demander_nuit(&self) {
        let Some(url) = &self.url else { return };
        {
            let mut d = self.derniere_demande.lock().unwrap();
            if !doit_demander(*d, Instant::now()) {
                return;
            }
            *d = Some(Instant::now());
        }
        match self.envoyer(url, false).await {
            Ok(()) => eprintln!("Machine IA éteinte : réveil demandé pour la nuit (03:00)."),
            Err(e) => eprintln!("Demande de réveil pour la nuit impossible : {e:#}"),
        }
    }

    /// Allume le PC tout de suite (action explicite de l'Utilisateur, avertie dans l'interface).
    pub async fn demander_maintenant(&self) -> Result<()> {
        let Some(url) = &self.url else { bail!("REVEIL_URL non configurée") };
        self.envoyer(url, true).await?;
        eprintln!("Réveil immédiat de la Machine IA demandé par l'Utilisateur.");
        Ok(())
    }

    async fn envoyer(&self, url: &str, maintenant: bool) -> Result<()> {
        let cible = if maintenant {
            format!("{url}/reveil?appli=iris&maintenant=1")
        } else {
            format!("{url}/reveil?appli=iris")
        };
        let r = self.http.post(cible).send().await.context("service de réveil injoignable")?;
        if !r.status().is_success() {
            bail!("service de réveil : HTTP {}", r.status());
        }
        Ok(())
    }

    /// Boucle du serveur : regarde chaque minute si la Machine IA répond (pour l'interface).
    pub async fn surveiller(self: std::sync::Arc<Self>, ollama_url: String) {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("client HTTP");
        loop {
            let allumee = http
                .get(format!("{}/api/version", ollama_url.trim_end_matches('/')))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            self.noter_machine_ia(allumee);
            tokio::time::sleep(INTERVALLE_SURVEILLANCE).await;
        }
    }
}

/// Au plus une demande de nuit toutes les 15 min (le worker réessaie toutes les 30 s).
fn doit_demander(derniere: Option<Instant>, maintenant: Instant) -> bool {
    derniere.is_none_or(|d| maintenant.duration_since(d) >= INTERVALLE_DEMANDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_demande_au_plus_toutes_les_15_minutes() {
        let t0 = Instant::now();
        assert!(doit_demander(None, t0));
        assert!(!doit_demander(Some(t0), t0 + Duration::from_secs(30)));
        assert!(!doit_demander(Some(t0), t0 + Duration::from_secs(14 * 60 + 59)));
        assert!(doit_demander(Some(t0), t0 + Duration::from_secs(15 * 60)));
    }

    #[tokio::test]
    async fn sans_url_rien_n_est_demande() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let r = Reveil::new(None);
        assert!(!r.actif());
        r.demander_nuit().await; // ne fait rien, ne panique pas
        assert!(r.demander_maintenant().await.is_err());
    }
}
