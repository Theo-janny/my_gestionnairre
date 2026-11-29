//! Interface web : connexion, boîte de réception unifiée, lecture et Correction des mails,
//! et déclenchement manuel de la Synchro. Rien n'est modifié chez le fournisseur depuis l'interface.

mod assets;
mod auth;
mod pages;

pub use auth::{LONGUEUR_MIN_MDP, hacher, mot_de_passe_provisoire};

use std::sync::Arc;

use anyhow::Result;
use axum::{
    Router,
    extract::FromRef,
    routing::{get, post},
};
use sqlx::PgPool;

use crate::synchro::Synchro;

#[derive(Clone)]
pub struct Etat {
    pub pool: PgPool,
    pub synchro: Arc<Synchro>,
}

impl FromRef<Etat> for PgPool {
    fn from_ref(e: &Etat) -> Self {
        e.pool.clone()
    }
}

impl FromRef<Etat> for Arc<Synchro> {
    fn from_ref(e: &Etat) -> Self {
        Arc::clone(&e.synchro)
    }
}

pub async fn serve(etat: Etat, addr: &str) -> Result<()> {
    let app = Router::new()
        .route("/", get(pages::boite))
        .route("/mail/{id}", get(pages::lire))
        .route("/mail/{id}/html", get(pages::corps_html))
        .route("/mail/{id}/categorie", post(pages::corriger))
        .route("/mail/{id}/lu", post(pages::marquer_lu))
        .route("/boites", get(pages::boites::page).post(pages::boites::ajouter))
        .route("/boites/{id}/retirer", get(pages::boites::confirmer_retrait).post(pages::boites::retirer))
        .route("/boites/{id}/principale", post(pages::organisation::definir_principale))
        .route("/taches", get(pages::organisation::taches).post(pages::organisation::ajouter_tache))
        .route("/taches/{id}/faite", post(pages::organisation::cocher))
        .route("/taches/{id}/supprimer", post(pages::organisation::supprimer_tache))
        .route("/rendez-vous", get(pages::organisation::rendez_vous))
        .route("/rendez-vous/{id}/accepter", post(pages::organisation::accepter))
        .route("/rendez-vous/{id}/ignorer", post(pages::organisation::ignorer))
        .route("/google/connexion", get(pages::organisation::connecter_google))
        .route("/google/retour", get(pages::organisation::retour_google))
        .route("/google/deconnecter", post(pages::organisation::deconnecter_google))
        .route("/synchro", post(pages::lancer_synchro).get(pages::etat_synchro))
        .route("/connexion", get(pages::connexion_page).post(pages::connexion))
        .route("/deconnexion", post(pages::deconnexion))
        .route("/mot-de-passe", get(pages::mdp_page).post(pages::mdp))
        .route("/style.css", get(assets::css))
        .route("/app.js", get(assets::js))
        .with_state(etat);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!("Interface : http://localhost:8080");
    axum::serve(listener, app).await?;
    Ok(())
}
