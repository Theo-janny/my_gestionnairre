//! Tri d'un mail par le LLM de la Machine IA (Ollama).
//! On ne parle à Ollama que par son URL réseau (voir docs/adr/0002).
//!
//! Le modèle répond par UNE lettre (A..E) ; la confiance est la probabilité de cette lettre
//! d'après les logprobs, normalisée sur les cinq lettres. Le chiffre que le modèle écrirait
//! lui-même n'est pas fiable (toujours ~0,95).

use anyhow::{Context, Result, bail};
use serde_json::json;

use crate::contexte::Contexte;
use crate::garde_fous;
use crate::mail::Mail;

pub const CATEGORIES: [(&str, &str); 5] = [
    ("A", "Important"),
    ("B", "Perso"),
    ("C", "Factures/Admin"),
    ("D", "Notifications"),
    ("E", "Pubs"),
];

#[derive(Debug)]
pub struct Verdict {
    pub categorie: &'static str,
    /// Absente quand le modèle réfléchit avant de répondre (logprobs inexploitables).
    pub confiance: Option<f32>,
    /// Raison pour laquelle un garde-fou a écarté le choix du modèle.
    pub garde_fou: Option<&'static str>,
    /// Catégorie reprise des Corrections passées, sans appel au modèle.
    pub memoire: bool,
}

/// L'appel n'a pas abouti parce que la Machine IA est injoignable : la tâche doit être reportée,
/// pas comptée comme un échec.
#[derive(Debug, thiserror::Error)]
#[error("Machine IA injoignable : {0}")]
pub struct Unreachable(pub String);

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Consignes {
    /// Premières consignes.
    V1,
    /// Consignes alignées sur les Corrections : ce qui touche un achat, un billet, un compte
    /// ou un code n'est jamais une Pub.
    V2,
}

pub struct Options {
    pub model: String,
    pub consignes: Consignes,
    pub reflexion: bool,
    pub garde_fous: bool,
    pub exemples: Exemples,
}

/// Comment utiliser les Corrections passées sur le même expéditeur.
#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
pub enum Exemples {
    /// Ne pas les utiliser.
    Aucun,
    /// Rejouées comme des échanges déjà faits avec le modèle.
    Messages,
    /// Listées en texte dans la demande.
    Texte,
    /// Sans IA : au moins 2 Corrections unanimes => on reprend cette Catégorie.
    Memoire,
}

const MEMOIRE_MIN: usize = 2;

impl Default for Options {
    fn default() -> Self {
        // Meilleur compromis mesuré sur les 148 Corrections du 21/11/2026 : 92,6 %, 1 mail utile en Pubs.
        Self { model: MODELE_PAR_DEFAUT.into(), consignes: Consignes::V1, reflexion: false, garde_fous: true, exemples: Exemples::Memoire }
    }
}

pub struct Classifier {
    http: reqwest::Client,
    url: String,
    opts: Options,
}

const CONSIGNES_V1: &str = "Tu tries les mails d'une personne. Réponds par UNE seule lettre majuscule, rien d'autre.
A = Important : demande une action ou une réponse de sa part, ou sujet sérieux (école, travail, santé, banque qui signale un problème).
B = Perso : écrit par un humain qu'elle connaît, conversation personnelle.
C = Factures/Admin : factures, reçus de paiement, confirmations de commande, documents administratifs.
D = Notifications : messages automatiques utiles (comptes, sécurité, livraisons, réseaux sociaux, newsletters choisies).
E = Pubs : promotion, marketing, soldes, offres commerciales.
En cas de doute entre E et une autre lettre, choisis l'autre lettre.";

const CONSIGNES_V2: &str = "Tu tries les mails d'une personne. Réponds par UNE seule lettre majuscule, rien d'autre.
A = Important : signale un problème ou demande une action de sa part : alerte de sécurité, connexion suspecte, espace de stockage plein, compte menacé ou bloqué, échéance, sujet sérieux (école, travail, santé, banque).
B = Perso : écrit personnellement par un humain qu'elle connaît.
C = Factures/Admin : factures, reçus de paiement, documents administratifs officiels.
D = Notifications : message automatique lié à un compte, un achat ou une réservation qu'elle a déjà, sans problème à régler : code de vérification demandé, billets, confirmation, livraison, rappel, mise à jour d'un service.
E = Pubs : message dont le but est de vendre ou de promouvoir : offres, soldes, nouveautés, événements, articles ou newsletters envoyés en masse.
Règle absolue : un mail qui concerne un achat déjà fait, un billet, un compte ou un code n'est JAMAIS E.
En cas de doute entre E et une autre lettre, choisis l'autre lettre.";

const EXCERPT_CHARS: usize = 1500;

/// Modèle utilisé par défaut (variable OLLAMA_MODEL pour en changer).
pub const MODELE_PAR_DEFAUT: &str = "qwen3:14b";

/// Client HTTP vers Ollama : un PC éteint est détecté en 5 s au lieu du délai TCP du système.
/// Pas de délai de requête : le premier appel après un réveil charge le modèle (plusieurs dizaines
/// de secondes).
pub fn client_ollama() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(5))
        .build()
        .expect("client HTTP")
}

impl Classifier {
    pub fn new(url: String, opts: Options) -> Self {
        Self { http: client_ollama(), url, opts }
    }

    pub async fn classify(&self, mail: &Mail, ctx: &Contexte) -> Result<Verdict> {
        if self.opts.exemples == Exemples::Memoire && ctx.exemples.len() >= MEMOIRE_MIN {
            let premiere = &ctx.exemples[0].categorie;
            if ctx.exemples.iter().all(|e| &e.categorie == premiere) {
                if let Some(&(_, categorie)) = CATEGORIES.iter().find(|(_, c)| c == premiere) {
                    return Ok(Verdict { categorie, confiance: Some(1.0), garde_fou: None, memoire: true });
                }
            }
        }

        let excerpt: String = mail.body.chars().take(EXCERPT_CHARS).collect();
        let mut user = format!(
            "De : {}
Objet : {}
Indices d'envoi de masse dans les en-têtes : {}

{}",
            mail.from_display(),
            mail.subject,
            if mail.signals.is_bulk() { "oui" } else { "non" },
            excerpt
        );
        if self.opts.exemples == Exemples::Texte && !ctx.exemples.is_empty() {
            user.push_str("

Pour information, voici comment la personne a classé de précédents mails de cet expéditeur :");
            for ex in &ctx.exemples {
                user.push_str(&format!("
- « {} » : {}", ex.objet.trim(), ex.categorie));
            }
        }
        let system = match self.opts.consignes {
            Consignes::V1 => CONSIGNES_V1,
            Consignes::V2 => CONSIGNES_V2,
        };

        // Les Corrections passées sur cet expéditeur sont rejouées comme des échanges déjà faits.
        let mut messages = vec![json!({ "role": "system", "content": system })];
        if self.opts.exemples == Exemples::Messages {
            for ex in &ctx.exemples {
                let Some((lettre, _)) = CATEGORIES.iter().find(|(_, c)| *c == ex.categorie) else {
                    continue;
                };
                messages.push(json!({
                    "role": "user",
                    "content": format!("De : {}
Objet : {}

{}", ex.expediteur, ex.objet, ex.extrait)
                }));
                messages.push(json!({ "role": "assistant", "content": lettre }));
            }
        }
        messages.push(json!({ "role": "user", "content": user }));

        let resp = self
            .http
            .post(format!("{}/api/chat", self.url))
            .json(&json!({
                "model": self.opts.model,
                "stream": false,
                "think": self.opts.reflexion,
                "logprobs": !self.opts.reflexion,
                "top_logprobs": 10,
                "options": {
                    "temperature": 0,
                    "num_predict": if self.opts.reflexion { 6000 } else { 1 }
                },
                "messages": messages
            }))
            .send()
            .await
            .map_err(|e| Unreachable(e.to_string()))?
            .error_for_status()?;
        let resp: serde_json::Value = resp.json().await?;

        let content = resp["message"]["content"].as_str().unwrap_or("").trim();
        // Avec réflexion, la lettre est en fin de réponse ; sans, c'est toute la réponse.
        let letter = content
            .chars()
            .rev()
            .find(|c| ('A'..='E').contains(c))
            .map(|c| c.to_string())
            .unwrap_or_default();
        let Some(&(_, mut categorie)) = CATEGORIES.iter().find(|(l, _)| *l == letter) else {
            bail!("réponse inattendue du modèle : {content:?}");
        };

        // Probabilité de chaque Catégorie, normalisée sur les cinq lettres.
        let probs: Option<Vec<f64>> = if self.opts.reflexion {
            None
        } else {
            let tops = resp["logprobs"][0]["top_logprobs"]
                .as_array()
                .context("réponse Ollama sans logprobs")?;
            let prob_of = |l: &str| -> f64 {
                tops.iter()
                    .filter(|t| t["token"].as_str().map(str::trim) == Some(l))
                    .filter_map(|t| t["logprob"].as_f64())
                    .map(f64::exp)
                    .sum()
            };
            let p: Vec<f64> = CATEGORIES.iter().map(|(l, _)| prob_of(l)).collect();
            let total: f64 = p.iter().sum();
            Some(p.into_iter().map(|x| if total > 0.0 { x / total } else { 0.0 }).collect())
        };

        let mut garde_fou = None;
        if self.opts.garde_fous {
            // Mail qui donne des consignes à l'IA : il ne doit ni se faire mettre en avant (Important,
            // Perso) ni cacher un vrai mail qui citerait ces formules (Pubs). Il reste visible dans la
            // boîte de réception, en Notifications ; Factures/Admin est gardé si le modèle l'a choisi.
            if let Some(formule) = garde_fous::consignes_pour_l_ia(mail) {
                if matches!(categorie, "Important" | "Perso" | "Pubs") {
                    eprintln!("Mail qui donne des consignes à l'IA (« {formule} ») : rangé en Notifications");
                    categorie = "Notifications";
                    garde_fou = Some("consignes pour l'IA");
                }
            }
            if categorie == "Pubs" {
                garde_fou = if ctx.correspondant { Some("correspondant") } else { garde_fous::jamais_pub(mail) };
                if garde_fou.is_some() {
                    // Deuxième choix du modèle, hors Pubs ; Notifications à défaut.
                    categorie = probs
                        .as_ref()
                        .and_then(|p| {
                            CATEGORIES
                                .iter()
                                .zip(p)
                                .filter(|((_, c), _)| *c != "Pubs")
                                .max_by(|a, b| a.1.total_cmp(b.1))
                                .filter(|(_, p)| **p > 0.0)
                                .map(|((_, c), _)| *c)
                        })
                        .unwrap_or("Notifications");
                }
            }
        }

        let confiance = probs.map(|p| {
            let i = CATEGORIES.iter().position(|(_, c)| *c == categorie).unwrap_or(0);
            p[i] as f32
        });

        Ok(Verdict { categorie, confiance, garde_fou, memoire: false })
    }
}
