//! Gestionnaire de mails : synchro des Boîtes mail vers PostgreSQL et tri par la Machine IA.
//! Rien n'est modifié chez le fournisseur à ce stade (lecture seule).

mod agenda;
mod classifier;
mod contexte;
mod evaluation;
mod extraction;
mod garde_fous;
mod google;
mod imap_source;
mod mail;
mod reveil;
mod secret;
mod sync;
mod synchro;
#[cfg(test)]
mod test_injection;
mod web;
mod worker;

use std::sync::Arc;

use anyhow::{Context, Result};
use synchro::env;
use clap::{Parser, Subcommand};
use sqlx::postgres::PgPoolOptions;

#[derive(Parser)]
#[command(about = "Gestionnaire de mails")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Récupère les nouveaux mails de toutes les Boîtes mail, met leur tri en file
    /// et met à jour les Correspondants depuis les mails envoyés.
    Sync,
    /// Trie les mails en attente avec la Machine IA.
    Worker {
        /// S'arrête quand la file est vide au lieu d'attendre de nouveaux mails.
        #[arg(long)]
        une_passe: bool,
    },
    /// Affiche la répartition des mails par Catégorie et l'état de la file.
    Etat,
    /// Lance l'interface web (http://localhost:8080) et la Synchro automatique de minuit.
    Serveur,
    /// Recharge le texte des mails déjà enregistrés (Catégories et Corrections conservées).
    RafraichirCorps,
    /// Gère les comptes Utilisateur de l'interface.
    Utilisateur {
        #[command(subcommand)]
        action: ActionUtilisateur,
    },
    /// Mesure le tri face aux Corrections, sans rien écrire en base.
    Evaluer {
        #[arg(long, default_value = classifier::MODELE_PAR_DEFAUT)]
        modele: String,
        #[arg(long, value_enum, default_value = "v1")]
        consignes: classifier::Consignes,
        /// Laisse le modèle réfléchir avant de répondre (plus lent).
        #[arg(long)]
        reflexion: bool,
        /// Désactive les garde-fous par règles.
        #[arg(long)]
        sans_garde_fous: bool,
        /// Usage des Corrections passées sur le même expéditeur.
        #[arg(long, value_enum, default_value = "memoire")]
        exemples: classifier::Exemples,
        /// Affiche les garde-fous déclenchés et la matrice de confusion.
        #[arg(long)]
        details: bool,
    },
}

#[derive(Subcommand)]
enum ActionUtilisateur {
    /// Crée un Utilisateur (ou donne un mot de passe à un Utilisateur qui n'en a pas encore)
    /// et affiche son mot de passe provisoire.
    Creer { identifiant: String },
    /// Remplace le mot de passe par un mot de passe provisoire et ferme toutes ses sessions.
    Reinitialiser { identifiant: String },
}

fn ollama_url() -> String {
    std::env::var("OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434".into())
}

#[tokio::main]
async fn main() -> Result<()> {
    // Dans Docker, les variables viennent déjà de env_file ; .env n'est qu'un secours.
    // Une ligne illisible arrête sa lecture : on le signale plutôt que de l'ignorer.
    // Le message d'erreur de dotenvy recopie la ligne fautive, qui peut contenir un mot de passe :
    // on n'affiche que sa position.
    match dotenvy::dotenv() {
        Err(dotenvy::Error::LineParse(_, index)) => eprintln!(
            "Attention : .env illisible vers le caractère {index} d'une ligne (valeur avec espaces à mettre entre guillemets ?). \
             Les variables suivantes peuvent manquer."
        ),
        Err(e) if !e.not_found() => eprintln!("Attention : lecture de .env impossible."),
        _ => {}
    }
    let cli = Cli::parse();
    // Fournisseur cryptographique de rustls pour les appels HTTPS (API Google).
    let _ = rustls::crypto::ring::default_provider().install_default();

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&env("DATABASE_URL")?)
        .await
        .context("connexion à PostgreSQL")?;
    sqlx::migrate!("./migrations").run(&pool).await?;

    match cli.cmd {
        Cmd::Sync => {
            let (nouveaux, echecs) = sync::recuperer_tout(&pool).await?;
            eprintln!("Synchro terminée : {nouveaux} nouveaux mails.");
            if !echecs.is_empty() {
                eprintln!("Échec pour : {}", echecs.join(", "));
            }
        }
        Cmd::Worker { une_passe } => {
            worker::run(&pool, &synchro::classifier_depuis_env(), une_passe, &reveil::Reveil::depuis_env()).await?;
        }
        Cmd::Evaluer { modele, consignes, reflexion, sans_garde_fous, exemples, details } => {
            let opts = classifier::Options {
                model: modele,
                consignes,
                reflexion,
                garde_fous: !sans_garde_fous,
                exemples,
            };
            let classifier = classifier::Classifier::new(ollama_url(), opts);
            evaluation::run(&pool, &classifier, details).await?;
        }
        Cmd::Serveur => {
            let r = Arc::new(reveil::Reveil::depuis_env());
            tokio::spawn(Arc::clone(&r).surveiller(ollama_url()));
            let s = Arc::new(synchro::Synchro::new(r));
            tokio::spawn(synchro::planifier(Arc::clone(&s), pool.clone()));
            web::serve(web::Etat { pool, synchro: s }, "0.0.0.0:8080").await?;
        }
        Cmd::RafraichirCorps => {
            sync::importer_depuis_env(&pool).await?;
            for b in sync::boites_configurees(&pool, None).await? {
                match &b.imap {
                    Ok(cfg) => {
                        let n = sync::rafraichir_corps(&pool, &b.boite, cfg).await?;
                        eprintln!("{} : {n} mails mis à jour.", b.adresse);
                    }
                    Err(e) => eprintln!("{} : {e:#}", b.adresse),
                }
            }
        }
        Cmd::Utilisateur { action } => {
            let (identifiant, creer) = match &action {
                ActionUtilisateur::Creer { identifiant } => (identifiant.trim(), true),
                ActionUtilisateur::Reinitialiser { identifiant } => (identifiant.trim(), false),
            };
            let provisoire = web::mot_de_passe_provisoire();
            let hash = web::hacher(&provisoire)?;
            let n = if creer {
                // Un Utilisateur déjà créé par la synchro (sans mot de passe) reçoit son premier mot de passe.
                sqlx::query(
                    "INSERT INTO utilisateur (identifiant, mot_de_passe_hash, doit_changer_mdp) VALUES ($1, $2, true)
                     ON CONFLICT (identifiant) DO UPDATE SET mot_de_passe_hash = EXCLUDED.mot_de_passe_hash,
                                                             doit_changer_mdp = true
                     WHERE utilisateur.mot_de_passe_hash IS NULL",
                )
                .bind(identifiant)
                .bind(&hash)
                .execute(&pool)
                .await?
                .rows_affected()
            } else {
                let mut tx = pool.begin().await?;
                let n = sqlx::query(
                    "UPDATE utilisateur SET mot_de_passe_hash = $2, doit_changer_mdp = true WHERE identifiant = $1",
                )
                .bind(identifiant)
                .bind(&hash)
                .execute(&mut *tx)
                .await?
                .rows_affected();
                sqlx::query("DELETE FROM session WHERE utilisateur_id = (SELECT id FROM utilisateur WHERE identifiant = $1)")
                    .bind(identifiant)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                n
            };
            if n == 0 {
                if creer {
                    anyhow::bail!("« {identifiant} » a déjà un mot de passe : utilise `utilisateur reinitialiser`.");
                }
                anyhow::bail!("Utilisateur « {identifiant} » introuvable.");
            }
            println!("Mot de passe provisoire de « {identifiant} » : {provisoire}");
            println!("Il devra être changé à la première connexion (au moins {} caractères).", web::LONGUEUR_MIN_MDP);
        }
        Cmd::Etat => {
            let cats: Vec<(Option<String>, i64, Option<f64>)> = sqlx::query_as(
                "SELECT categorie, count(*), avg(confiance)::float8 FROM mail GROUP BY 1 ORDER BY 2 DESC",
            )
            .fetch_all(&pool)
            .await?;
            println!("Catégorie        Mails  Confiance moy.");
            for (c, n, conf) in cats {
                println!(
                    "{:<16} {:>5}  {}",
                    c.unwrap_or_else(|| "(non trié)".into()),
                    n,
                    conf.map(|x| format!("{x:.2}")).unwrap_or_default()
                );
            }
            let file: Vec<(String, i64)> =
                sqlx::query_as("SELECT statut, count(*) FROM tache_ia GROUP BY 1 ORDER BY 1")
                    .fetch_all(&pool)
                    .await?;
            println!("\nFile de la Machine IA :");
            for (s, n) in file {
                println!("  {s:<11} {n}");
            }
        }
    }
    Ok(())
}
