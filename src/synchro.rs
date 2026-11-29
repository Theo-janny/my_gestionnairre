//! La Synchro : récupérer les nouveaux mails puis les trier, chaque nuit à minuit
//! (heure de Paris) ou à la demande depuis l'interface. Une seule Synchro à la fois.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use sqlx::PgPool;

use crate::{classifier, reveil::Reveil, sync, worker};

pub fn env(key: &str) -> Result<String> {
    std::env::var(key).with_context(|| format!("variable {key} manquante (voir .env.example)"))
}

pub fn classifier_depuis_env() -> classifier::Classifier {
    let opts = classifier::Options {
        model: std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| classifier::MODELE_PAR_DEFAUT.into()),
        ..Default::default()
    };
    classifier::Classifier::new(
        std::env::var("OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434".into()),
        opts,
    )
}

#[derive(Clone)]
pub struct Bilan {
    pub fini_le: DateTime<Utc>,
    pub ok: bool,
    pub message: String,
}

pub struct Synchro {
    en_cours: AtomicBool,
    dernier: Mutex<Option<Bilan>>,
    reveil: Arc<Reveil>,
}

impl Synchro {
    pub fn new(reveil: Arc<Reveil>) -> Self {
        Self { en_cours: AtomicBool::new(false), dernier: Mutex::new(None), reveil }
    }

    pub fn reveil(&self) -> &Reveil {
        &self.reveil
    }

    pub fn en_cours(&self) -> bool {
        self.en_cours.load(Ordering::SeqCst)
    }

    pub fn dernier(&self) -> Option<Bilan> {
        self.dernier.lock().ok().and_then(|d| d.clone())
    }

    /// Lance une Synchro en arrière-plan. Renvoie `false` si une Synchro tourne déjà.
    /// `allumer` : l'Utilisateur a demandé (et confirmé) d'allumer le PC pour trier tout de suite.
    pub fn lancer(self: &Arc<Self>, pool: PgPool, origine: &'static str, allumer: bool) -> bool {
        if self.en_cours.swap(true, Ordering::SeqCst) {
            return false;
        }
        let moi = Arc::clone(self);
        tokio::spawn(async move {
            eprintln!("Synchro ({origine}) : début.");
            let reveil_demande = allumer && !moi.reveil.machine_ia_allumee() && match moi.reveil.demander_maintenant().await {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("Réveil immédiat impossible : {e:#}");
                    false
                }
            };
            let bilan = match executer(&pool, &moi.reveil, reveil_demande).await {
                Ok((message, ok)) => Bilan { fini_le: Utc::now(), ok, message },
                Err(e) => Bilan { fini_le: Utc::now(), ok: false, message: format!("Échec : {e:#}") },
            };
            eprintln!("Synchro ({origine}) : {}", bilan.message);
            if let Ok(mut d) = moi.dernier.lock() {
                *d = Some(bilan);
            }
            moi.en_cours.store(false, Ordering::SeqCst);
        });
        true
    }
}

async fn executer(pool: &PgPool, reveil: &Reveil, reveil_demande: bool) -> Result<(String, bool)> {
    let (nouveaux, echecs) = sync::recuperer_tout(pool).await?;
    let t = worker::run(pool, &classifier_depuis_env(), true, reveil).await?;

    let mut message = match nouveaux {
        0 => "Aucun nouveau mail".to_string(),
        1 => "1 nouveau mail".to_string(),
        n => format!("{n} nouveaux mails"),
    };
    if t.tries > 0 {
        message.push_str(&format!(", {} triés", t.tries));
    }
    if t.rendez_vous > 0 {
        message.push_str(&format!(" · {} rendez-vous à valider", t.rendez_vous));
    }
    if t.taches > 0 {
        message.push_str(&format!(" · {} tâches ajoutées", t.taches));
    }
    if t.machine_ia_injoignable {
        message.push_str(message_machine_ia(reveil.actif(), reveil_demande));
    }
    if !echecs.is_empty() {
        message.push_str(&format!(" · Échec pour {}", echecs.join(", ")));
    }
    Ok((message, echecs.is_empty()))
}

fn message_machine_ia(reveil_actif: bool, reveil_demande: bool) -> &'static str {
    match (reveil_actif, reveil_demande) {
        (_, true) => " · Machine IA en cours de réveil : les mails seront triés dans quelques minutes",
        (true, false) => " · Machine IA éteinte : tri cette nuit vers 3 h",
        (false, false) => " · Machine IA injoignable : le tri reprendra quand le PC sera allumé",
    }
}

/// Prochain minuit à Paris (gère les changements d'heure).
fn prochain_minuit(maintenant: DateTime<Utc>) -> DateTime<Utc> {
    let demain = maintenant.with_timezone(&Paris).date_naive() + Duration::days(1);
    Paris
        .from_local_datetime(&demain.and_time(NaiveTime::MIN))
        .earliest()
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(maintenant + Duration::hours(24))
}

/// Boucle du serveur : une Synchro chaque nuit à minuit.
pub async fn planifier(synchro: Arc<Synchro>, pool: PgPool) {
    loop {
        let cible = prochain_minuit(Utc::now());
        eprintln!("Prochaine Synchro automatique : {}", cible.with_timezone(&Paris).format("%d/%m/%Y %H:%M"));
        let attente = (cible - Utc::now()).to_std().unwrap_or_default();
        tokio::time::sleep(attente).await;
        if !synchro.lancer(pool.clone(), "minuit", false) {
            eprintln!("Synchro de minuit sautée : une Synchro est déjà en cours.");
        }
        // Évite de relancer deux fois si le réveil arrive un poil avant minuit.
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_selon_le_reveil() {
        assert!(message_machine_ia(true, true).contains("en cours de réveil"));
        assert!(message_machine_ia(true, false).contains("cette nuit"));
        assert!(message_machine_ia(false, false).contains("injoignable"));
    }

    #[test]
    fn minuit_heure_de_paris() {
        // 21/11/2026 15:00 UTC = 16:00 à Paris (hiver, UTC+1) → minuit du 22 = 23:00 UTC le 21.
        let t = Utc.with_ymd_and_hms(2026, 11, 21, 15, 0, 0).unwrap();
        assert_eq!(prochain_minuit(t), Utc.with_ymd_and_hms(2026, 11, 21, 23, 0, 0).unwrap());
        // En été (UTC+2) : minuit = 22:00 UTC la veille.
        let t = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap();
        assert_eq!(prochain_minuit(t), Utc.with_ymd_and_hms(2026, 7, 1, 22, 0, 0).unwrap());
        // Juste après minuit : c'est le minuit suivant.
        let t = Utc.with_ymd_and_hms(2026, 11, 21, 23, 0, 30).unwrap();
        assert_eq!(prochain_minuit(t), Utc.with_ymd_and_hms(2026, 11, 22, 23, 0, 0).unwrap());
    }
}
