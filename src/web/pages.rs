//! Pages de l'interface. Chaque requête sur des mails est filtrée par l'Utilisateur connecté :
//! personne ne voit les Boîtes mail d'un autre.
//!
//! Tout est rendu côté serveur (fonctionne sans JavaScript) ; `app.js` ne fait que remplacer
//! `#app` sans recharger la page, pour que la navigation soit instantanée.

use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use chrono::{DateTime, Datelike, Duration, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use maud::{DOCTYPE, Markup, PreEscaped, html};
use serde::Deserialize;
use sqlx::PgPool;

use super::auth::{self, Connecte, ConnecteProvisoire, LONGUEUR_MIN_MDP};
use crate::classifier::CATEGORIES;
use crate::synchro::Synchro;
use std::sync::Arc;

const PAR_PAGE: i64 = 50;

type Erreur = (StatusCode, String);

fn err500(e: impl std::fmt::Display) -> Erreur {
    eprintln!("erreur interne : {e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Erreur interne".into())
}

// ---------- Utilitaires d'affichage ----------

fn document(titre: &str, corps: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="fr" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (titre) }
                link rel="stylesheet" href="/style.css";
                script src="/app.js" defer {}
            }
            body { (corps) }
        }
    }
}

const MOIS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre",
    "décembre",
];

fn groupe_date(d: Option<DateTime<Utc>>) -> String {
    let Some(d) = d else { return "Sans date".into() };
    let jour = d.with_timezone(&Paris).date_naive();
    let auj = Utc::now().with_timezone(&Paris).date_naive();
    match (auj - jour).num_days() {
        ..=0 => "Aujourd'hui".into(),
        1 => "Hier".into(),
        2..=6 => "Cette semaine".into(),
        _ if jour.year() == auj.year() => {
            let m = MOIS[jour.month0() as usize];
            let mut c = m.chars();
            c.next().map(|p| p.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
        _ => format!("{} {}", MOIS[jour.month0() as usize], jour.year()),
    }
}

/// Abréviations usuelles (ne jamais couper un nom de mois par octets : « août » a un « û »).
const MOIS_COURTS: [&str; 12] =
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

fn date_courte(d: Option<DateTime<Utc>>) -> String {
    let Some(d) = d else { return String::new() };
    let local = d.with_timezone(&Paris);
    let maintenant = Utc::now().with_timezone(&Paris);
    let ecart = maintenant.date_naive() - local.date_naive();
    if ecart.num_days() <= 0 {
        local.format("%H:%M").to_string()
    } else if ecart < Duration::days(7) {
        ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."][local.weekday().num_days_from_monday() as usize].into()
    } else if local.year() == maintenant.year() {
        format!("{} {}", local.day(), MOIS_COURTS[local.month0() as usize])
    } else {
        local.format("%d/%m/%Y").to_string()
    }
}

fn date_longue(d: Option<DateTime<Utc>>) -> String {
    let Some(d) = d else { return String::new() };
    let l = d.with_timezone(&Paris);
    format!("{} {} {} à {}", l.day(), MOIS[l.month0() as usize], l.year(), l.format("%H:%M"))
}

fn classe_categorie(c: &str) -> &'static str {
    match c {
        "Important" => "c-important",
        "Perso" => "c-perso",
        "Factures/Admin" => "c-factures",
        "Notifications" => "c-notif",
        "Pubs" => "c-pubs",
        _ => "c-aucune",
    }
}

/// Initiales et teinte stable pour l'avatar d'un expéditeur.
fn avatar(nom: Option<&str>, adresse: Option<&str>) -> Markup {
    let source = nom.filter(|n| !n.trim().is_empty()).or(adresse).unwrap_or("?");
    let mots: Vec<&str> = source.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect();
    let initiales: String = match mots.as_slice() {
        [] => "?".into(),
        [un] => un.chars().take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    let cle = adresse.unwrap_or(source).to_lowercase();
    let teinte = cle.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619)) % 360;
    html! { span.avatar style={ "--h:" (teinte) } aria-hidden="true" { (initiales.to_uppercase()) } }
}

/// N'accepte qu'un chemin local, pour qu'un lien piégé ne puisse pas rediriger ailleurs.
fn retour_sur(retour: Option<&str>, defaut: &str) -> String {
    match retour {
        Some(r) if r.starts_with('/') && !r.starts_with("//") && !r.starts_with("/\\") => r.to_string(),
        _ => defaut.to_string(),
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

const ICONE_BOITE: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 13h4l2 3h4l2-3h4M5 5h14l1 8v6H4v-6z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>"#;
const ICONE_RETOUR: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICONE_SYNCHRO: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 11a8 8 0 0 0-14.3-4.9L4 8M4 4v4h4M4 13a8 8 0 0 0 14.3 4.9L20 16M20 20v-4h-4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICONE_NOTES: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6h11M9 12h11M9 18h11M4 6l1 1 2-2M4 12l1 1 2-2M4 18l1 1 2-2" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const ICONE_AGENDA: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="4" y="5" width="16" height="15" rx="2" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M4 10h16M9 3v4M15 3v4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>"#;
const ICONE_RECHERCHE: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M16 16l4 4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>"#;

// ---------- Paramètres de navigation ----------

/// Tout passe en texte : un champ vide (« Toutes les boîtes ») ne doit pas faire échouer la page.
#[derive(Deserialize, Default, Clone)]
pub struct Params {
    /// Une Catégorie, « pubs », « non-tries », ou vide (tout sauf les Pubs).
    vue: Option<String>,
    boite: Option<String>,
    q: Option<String>,
    page: Option<String>,
    /// Message de confirmation à afficher (Catégorie qui vient d'être choisie).
    ok: Option<String>,
    /// Afficher les images distantes du mail ouvert.
    images: Option<String>,
    /// Afficher la version texte plutôt que HTML.
    texte: Option<String>,
    /// Ne montrer que les mails non lus.
    nonlus: Option<String>,
}

impl Params {
    fn vue(&self) -> &str {
        self.vue.as_deref().unwrap_or("")
    }
    fn boite(&self) -> Option<i64> {
        self.boite.as_deref().and_then(|b| b.parse().ok())
    }
    fn q(&self) -> &str {
        self.q.as_deref().map(str::trim).unwrap_or("")
    }
    fn nonlus(&self) -> bool {
        self.nonlus.as_deref().is_some_and(|v| !v.is_empty() && v != "0")
    }
    fn page(&self) -> i64 {
        self.page.as_deref().and_then(|p| p.parse().ok()).unwrap_or(1).max(1)
    }

    /// Paramètres qui définissent la liste affichée (et rien d'autre).
    fn qs_liste(&self, page: i64) -> String {
        let mut p = vec![];
        if !self.vue().is_empty() {
            p.push(format!("vue={}", urlencode(self.vue())));
        }
        if let Some(b) = self.boite() {
            p.push(format!("boite={b}"));
        }
        if !self.q().is_empty() {
            p.push(format!("q={}", urlencode(self.q())));
        }
        if self.nonlus() {
            p.push("nonlus=1".into());
        }
        if page > 1 {
            p.push(format!("page={page}"));
        }
        p.join("&")
    }

    fn avec_qs(chemin: &str, qs: &str) -> String {
        if qs.is_empty() { chemin.to_string() } else { format!("{chemin}?{qs}") }
    }

    fn url_liste(&self, page: i64) -> String {
        Self::avec_qs("/", &self.qs_liste(page))
    }

    fn url_mail(&self, id: i64) -> String {
        Self::avec_qs(&format!("/mail/{id}"), &self.qs_liste(self.page()))
    }

    fn avec_vue(&self, vue: &str) -> Params {
        Params { vue: Some(vue.into()), page: None, ok: None, images: None, texte: None, ..self.clone() }
    }

    fn avec_nonlus(&self, nonlus: bool) -> Params {
        Params { nonlus: nonlus.then(|| "1".into()), page: None, ok: None, images: None, texte: None, ..self.clone() }
    }

    fn avec_boite(&self, boite: Option<i64>) -> Params {
        Params { boite: boite.map(|b| b.to_string()), page: None, ok: None, images: None, texte: None, ..self.clone() }
    }
}

// ---------- Données ----------

struct Ligne {
    id: i64,
    nom: Option<String>,
    adresse: Option<String>,
    objet: String,
    extrait: String,
    date: Option<DateTime<Utc>>,
    categorie: Option<String>,
    corrige: bool,
    boite: String,
    lu: bool,
}

type LigneSql =
    (i64, Option<String>, Option<String>, String, String, Option<DateTime<Utc>>, Option<String>, bool, String, bool);

async fn charger_liste(pool: &PgPool, moi: i64, p: &Params) -> Result<(Vec<Ligne>, bool), Erreur> {
    let q = p.q();
    let motif = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let vue = match p.vue() {
        "pubs" => "Pubs",
        v => v,
    };
    // La Catégorie affichée est la Correction de l'Utilisateur si elle existe, sinon celle de l'IA.
    let lignes: Vec<LigneSql> = sqlx::query_as(
        "SELECT m.id, m.expediteur_nom, m.expediteur_adresse, m.objet, left(m.corps_texte, 200),
                m.date_envoi, coalesce(c.categorie, m.categorie), c.categorie IS NOT NULL, b.adresse, m.lu
         FROM mail m
         JOIN boite_mail b ON b.id = m.boite_mail_id
         LEFT JOIN correction c ON c.mail_id = m.id
         WHERE b.utilisateur_id = $1
           AND (NOT $8 OR NOT m.lu)
           AND ($2::bigint IS NULL OR b.id = $2)
           AND CASE $3
                 WHEN '' THEN coalesce(c.categorie, m.categorie) IS DISTINCT FROM 'Pubs'
                 WHEN 'non-tries' THEN coalesce(c.categorie, m.categorie) IS NULL
                 ELSE coalesce(c.categorie, m.categorie) = $3
               END
           AND ($4 = '' OR m.objet ILIKE $5 OR m.expediteur_nom ILIKE $5
                OR m.expediteur_adresse ILIKE $5 OR m.corps_texte ILIKE $5)
         ORDER BY m.date_envoi DESC NULLS LAST, m.id DESC
         LIMIT $6 OFFSET $7",
    )
    .bind(moi)
    .bind(p.boite())
    .bind(vue)
    .bind(q)
    .bind(&motif)
    .bind(PAR_PAGE + 1)
    .bind((p.page() - 1) * PAR_PAGE)
    .bind(p.nonlus())
    .fetch_all(pool)
    .await
    .map_err(err500)?;
    let suivante = lignes.len() as i64 > PAR_PAGE;
    let lignes = lignes
        .into_iter()
        .take(PAR_PAGE as usize)
        .map(|(id, nom, adresse, objet, extrait, date, categorie, corrige, boite, lu)| Ligne {
            id,
            nom,
            adresse,
            objet,
            extrait: extrait.split_whitespace().collect::<Vec<_>>().join(" "),
            date,
            categorie,
            corrige,
            boite,
            lu,
        })
        .collect();
    Ok((lignes, suivante))
}

struct Barre {
    compteurs: Vec<(Option<String>, i64, i64)>,
    boites: Vec<(i64, String)>,
    taches_ouvertes: i64,
    rdv_a_valider: i64,
}

impl Barre {
    /// (total, non lus) d'une Catégorie.
    fn compte(&self, c: Option<&str>) -> (i64, i64) {
        self.compteurs
            .iter()
            .filter(|(k, _, _)| k.as_deref() == c)
            .fold((0, 0), |(t, n), (_, a, b)| (t + a, n + b))
    }
    fn hors_pubs(&self) -> (i64, i64) {
        self.compteurs
            .iter()
            .filter(|(k, _, _)| k.as_deref() != Some("Pubs"))
            .fold((0, 0), |(t, n), (_, a, b)| (t + a, n + b))
    }
}

async fn charger_barre(pool: &PgPool, moi: i64, p: &Params) -> Result<Barre, Erreur> {
    let compteurs = sqlx::query_as(
        "SELECT coalesce(c.categorie, m.categorie), count(*), count(*) FILTER (WHERE NOT m.lu)
         FROM mail m JOIN boite_mail b ON b.id = m.boite_mail_id
         LEFT JOIN correction c ON c.mail_id = m.id
         WHERE b.utilisateur_id = $1 AND ($2::bigint IS NULL OR b.id = $2)
         GROUP BY 1",
    )
    .bind(moi)
    .bind(p.boite())
    .fetch_all(pool)
    .await
    .map_err(err500)?;
    let boites = sqlx::query_as("SELECT id, adresse FROM boite_mail WHERE utilisateur_id = $1 ORDER BY adresse")
        .bind(moi)
        .fetch_all(pool)
        .await
        .map_err(err500)?;
    let (taches_ouvertes, rdv_a_valider): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tache WHERE utilisateur_id = $1 AND NOT faite),
                (SELECT count(*) FROM rendez_vous WHERE utilisateur_id = $1 AND statut = 'suggere' AND debut > now())",
    )
    .bind(moi)
    .fetch_one(pool)
    .await
    .map_err(err500)?;
    Ok(Barre { compteurs, boites, taches_ouvertes, rdv_a_valider })
}

// ---------- Structure de l'application ----------

fn titre_vue(vue: &str) -> &str {
    match vue {
        "" => "Boîte de réception",
        "pubs" => "Pubs",
        "non-tries" => "Non triés",
        v => v,
    }
}

/// Avertissement affiché avant d'allumer le PC à la demande (il sert aussi à Théo pour jouer ou travailler).
const AVERTISSEMENT_REVEIL: &str = "Le PC de Théo (Machine IA) est éteint. Le trier maintenant va l'allumer à distance : il s'éteindra tout seul une fois le tri fini, sauf si quelqu'un s'y connecte.

Sans cela, les mails seront triés cette nuit vers 3 h.

Allumer le PC maintenant ?";

fn barre_laterale(moi: &Connecte, p: &Params, barre: &Barre, synchro: &Synchro, ici: &str) -> Markup {
    let en_cours = synchro.en_cours();
    let dernier = synchro.dernier();
    let pc_eteint = synchro.reveil().actif() && !synchro.reveil().machine_ia_allumee();
    let vue = p.vue();
    // Le compteur affiche les non-lus (en gras) ; le total est dans l'infobulle.
    let entree = |valeur: &str, libelle: &str, (total, non_lus): (i64, i64), icone: Markup| {
        html! {
            a.nav-entree.actif[vue == valeur] href=(p.avec_vue(valeur).url_liste(1)) aria-current=[(vue == valeur).then_some("page")] {
                (icone)
                span.nav-libelle { (libelle) }
                @if non_lus > 0 {
                    span.nav-compte.nav-non-lus title={ (non_lus) " non lus sur " (total) } { (non_lus) }
                } @else if total > 0 {
                    span.nav-compte title={ (total) " mails, tous lus" } {}
                }
            }
        }
    };
    let pastille = |c: &str| html! { span class={ "pastille " (classe_categorie(c)) } {} };
    html! {
        aside.barre-laterale {
            div.marque { span.logo-carre { "I" } span { "Iris" } }
            nav.nav aria-label="Catégories" {
                (entree("", "Boîte de réception", barre.hors_pubs(), html! { span.nav-icone { (PreEscaped(ICONE_BOITE)) } }))
                @for (_, c) in CATEGORIES.iter().filter(|(_, c)| *c != "Pubs") {
                    (entree(c, c, barre.compte(Some(c)), pastille(c)))
                }
                div.nav-sep {}
                (entree("pubs", "Pubs", barre.compte(Some("Pubs")), pastille("Pubs")))
                @if barre.compte(None).0 > 0 {
                    (entree("non-tries", "Non triés", barre.compte(None), pastille("")))
                }
            }
            @if barre.boites.len() > 1 {
                nav.nav.nav-boites aria-label="Boîtes mail" {
                    div.nav-titre { "Boîtes mail" }
                    a.nav-entree.actif[p.boite().is_none()] href=(p.avec_boite(None).url_liste(1)) { span.nav-libelle { "Toutes" } }
                    @for (id, adresse) in &barre.boites {
                        a.nav-entree.actif[p.boite() == Some(*id)] href=(p.avec_boite(Some(*id)).url_liste(1)) {
                            span.nav-libelle title=(adresse) { (adresse) }
                        }
                    }
                }
            }
            nav.nav aria-label="Organisation" {
                div.nav-titre { "Organisation" }
                a.nav-entree.actif[p.vue() == "@taches"] href="/taches" {
                    span.nav-icone { (PreEscaped(ICONE_NOTES)) }
                    span.nav-libelle { "Bloc-notes" }
                    @if barre.taches_ouvertes > 0 { span.nav-compte { (barre.taches_ouvertes) } }
                }
                a.nav-entree.actif[p.vue() == "@rdv"] href="/rendez-vous" {
                    span.nav-icone { (PreEscaped(ICONE_AGENDA)) }
                    span.nav-libelle { "Rendez-vous" }
                    @if barre.rdv_a_valider > 0 {
                        span.nav-compte.nav-non-lus title="à valider" { (barre.rdv_a_valider) }
                    }
                }
            }
            div.synchro data-en-cours=[en_cours.then_some("1")] {
                form method="post" action="/synchro" {
                    input type="hidden" name="retour" value=(ici);
                    button.bouton-synchro disabled[en_cours] title="Récupérer et trier les nouveaux mails" {
                        span.synchro-icone { (PreEscaped(ICONE_SYNCHRO)) }
                        span { @if en_cours { "Synchro en cours…" } @else { "Synchroniser" } }
                    }
                }
                @if pc_eteint && !en_cours {
                    form method="post" action="/synchro" data-confirmer=(AVERTISSEMENT_REVEIL) {
                        input type="hidden" name="retour" value=(ici);
                        input type="hidden" name="allumer" value="1";
                        button.lien.synchro-allumer title="Allume le PC de Théo (Machine IA) pour trier tout de suite" {
                            "Allumer le PC et trier maintenant"
                        }
                    }
                }
                p.synchro-info {
                    @if let Some(b) = &dernier {
                        span.erreur[!b.ok] { (date_courte(Some(b.fini_le))) " · " (b.message) }
                        br;
                    }
                    "Automatique chaque nuit à minuit"
                    @if pc_eteint {
                        br;
                        "Machine IA éteinte : tri vers 3 h"
                    }
                }
            }
            div.compte {
                (avatar(Some(&moi.identifiant), None))
                div.compte-infos {
                    span.compte-nom { (moi.identifiant) }
                    div.compte-liens {
                        a href="/boites" data-plein { "Boîtes mail" }
                        a href="/mot-de-passe" data-plein { "Mot de passe" }
                        form method="post" action="/deconnexion" data-plein { button.lien { "Déconnexion" } }
                    }
                }
            }
        }
    }
}

/// Associe à chaque mail l'intitulé de son groupe de dates, seulement quand le groupe change.
fn avec_groupes(lignes: &[Ligne]) -> Vec<(Option<String>, &Ligne)> {
    let mut prec: Option<String> = None;
    lignes
        .iter()
        .map(|l| {
            let g = groupe_date(l.date);
            let nouveau = (prec.as_deref() != Some(g.as_str())).then(|| g.clone());
            prec = Some(g);
            (nouveau, l)
        })
        .collect()
}

fn colonne_liste(p: &Params, lignes: &[Ligne], suivante: bool, ouvert: Option<i64>, multi_boites: bool) -> Markup {
    let vue = p.vue();
    html! {
        section.col-liste aria-label="Liste des mails" {
            header.liste-entete {
                div.liste-titre {
                    h1 { (titre_vue(vue)) }
                    div.filtre-lu role="group" aria-label="Filtrer par état de lecture" {
                        a.filtre.actif[!p.nonlus()] href=(p.avec_nonlus(false).url_liste(1)) { "Tous" }
                        a.filtre.actif[p.nonlus()] href=(p.avec_nonlus(true).url_liste(1)) { "Non lus" }
                    }
                }
                form.recherche role="search" method="get" action="/" {
                    @if !vue.is_empty() { input type="hidden" name="vue" value=(vue); }
                    @if let Some(b) = p.boite() { input type="hidden" name="boite" value=(b); }
                    @if p.nonlus() { input type="hidden" name="nonlus" value="1"; }
                    span.recherche-icone { (PreEscaped(ICONE_RECHERCHE)) }
                    input type="search" name="q" value=(p.q()) placeholder="Rechercher" aria-label="Rechercher dans les mails" autocomplete="off";
                }
            }
            @if vue == "pubs" {
                p.bandeau { "Les Pubs ne sont jamais supprimées. Ouvre un mail pour le marquer « Pas une pub »." }
            }
            div.liste data-cle=(p.qs_liste(p.page())) {
                @if lignes.is_empty() {
                    div.vide {
                        @if p.q().is_empty() { "Rien ici pour l'instant." } @else { "Aucun mail ne correspond à « " (p.q()) " »." }
                    }
                }
                @for (groupe, l) in avec_groupes(lignes) {
                    @if let Some(g) = groupe {
                        div.groupe { (g) }
                    }
                    a.ligne.selection[ouvert == Some(l.id)].non-lu[!l.lu] href=(p.url_mail(l.id)) data-id=(l.id)
                        aria-label=[(!l.lu).then_some("Non lu")] {
                        span.point-non-lu aria-hidden="true" {}
                        (avatar(l.nom.as_deref(), l.adresse.as_deref()))
                        div.ligne-corps {
                            div.ligne-haut {
                                span.ligne-de { (l.nom.as_deref().filter(|n| !n.is_empty()).or(l.adresse.as_deref()).unwrap_or("(inconnu)")) }
                                span.ligne-date { (date_courte(l.date)) }
                            }
                            div.ligne-objet { (l.objet) }
                            div.ligne-bas {
                                span.ligne-extrait { (l.extrait) }
                                @if let Some(c) = &l.categorie {
                                    @if vue.is_empty() || vue == "non-tries" {
                                        span class={ "puce " (classe_categorie(c)) } title=(if l.corrige { "Corrigé par toi" } else { "Choix de l'IA" }) { (c) }
                                    }
                                }
                                @if multi_boites && p.boite().is_none() { span.ligne-boite { (l.boite) } }
                            }
                        }
                    }
                }
                @if p.page() > 1 || suivante {
                    nav.pages {
                        @if p.page() > 1 { a.bouton href=(p.url_liste(p.page() - 1)) { "← Plus récents" } } @else { span {} }
                        @if suivante { a.bouton href=(p.url_liste(p.page() + 1)) { "Plus anciens →" } }
                    }
                }
            }
        }
    }
}

fn vide_lecture() -> Markup {
    html! {
        section.col-lecture.lecture-vide aria-label="Lecture" {
            div {
                div.vide-icone { (PreEscaped(ICONE_BOITE)) }
                p { "Sélectionne un mail pour le lire." }
                p.raccourcis {
                    kbd { "j" } " " kbd { "k" } " naviguer · " kbd { "/" } " rechercher · " kbd { "1" } "–" kbd { "5" } " classer · " kbd { "u" } " non lu · " kbd { "Échap" } " fermer"
                }
            }
        }
    }
}

struct MailOuvert {
    id: i64,
    nom: Option<String>,
    adresse: Option<String>,
    objet: String,
    corps: String,
    html: Option<String>,
    date: Option<DateTime<Utc>>,
    ia: Option<String>,
    confiance: Option<f32>,
    correction: Option<String>,
    boite: String,
}

fn images_distantes(html: &str) -> bool {
    let h = html.to_ascii_lowercase();
    h.contains("src=\"http") || h.contains("src='http") || h.contains("src=http") || h.contains("url(http")
}

/// Remet le mail en non lu et revient à la liste (rester sur le mail le relirait aussitôt).
fn bouton_non_lu(p: &Params, id: i64) -> Markup {
    html! {
        form.marquer-non-lu method="post" action={ "/mail/" (id) "/lu" } {
            input type="hidden" name="lu" value="0";
            input type="hidden" name="retour" value=(p.url_liste(p.page()));
            button.bouton-texte title="Marquer comme non lu (u)" { span.pastille-non-lu {} "Marquer non lu" }
        }
    }
}

fn colonne_lecture(p: &Params, m: &MailOuvert) -> Markup {
    let actuelle = m.correction.as_deref().or(m.ia.as_deref());
    let ici = p.url_mail(m.id);
    let montrer_texte = p.texte.is_some() || m.html.is_none();
    let images = p.images.is_some();
    let qs = p.qs_liste(p.page());
    let bascule = |param: &str| Params::avec_qs(&format!("/mail/{}", m.id), &[qs.as_str(), param].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("&"));
    html! {
        section.col-lecture aria-label="Lecture" {
            div.lecture-barre {
                a.bouton-icone.fermer href=(p.url_liste(p.page())) aria-label="Retour à la liste" title="Retour (Échap)" { (PreEscaped(ICONE_RETOUR)) }
                div.lecture-barre-titre { (m.objet) }
                (bouton_non_lu(p, m.id))
            }
            div.lecture-defile {
                header.lecture-entete {
                    div.lecture-titre {
                        h2 { (m.objet) }
                        (bouton_non_lu(p, m.id))
                    }
                    div.expediteur {
                        (avatar(m.nom.as_deref(), m.adresse.as_deref()))
                        div {
                            div.exp-nom {
                                (m.nom.as_deref().filter(|n| !n.is_empty()).or(m.adresse.as_deref()).unwrap_or("(inconnu)"))
                                @if m.nom.as_deref().is_some_and(|n| !n.is_empty()) {
                                    @if let Some(a) = &m.adresse { span.exp-adresse { (a) } }
                                }
                            }
                            div.exp-meta { (date_longue(m.date)) " · reçu sur " (m.boite) }
                        }
                    }
                }
                section.classement aria-label="Catégorie" {
                    div.classement-info {
                        @if let Some(c) = actuelle {
                            span class={ "puce " (classe_categorie(c)) } { (c) }
                            @if m.correction.is_some() {
                                span.doux { "Classé par toi" }
                            } @else if let Some(conf) = m.confiance {
                                span.doux { "Classé par l'IA · " (format!("{:.0}", conf * 100.0)) " %" }
                            }
                        } @else {
                            span.doux { "Pas encore trié" }
                        }
                    }
                    form.segments method="post" action={ "/mail/" (m.id) "/categorie" } {
                        input type="hidden" name="retour" value=(ici);
                        @for (i, (_, c)) in CATEGORIES.iter().enumerate() {
                            button.segment.actif[actuelle == Some(*c)] name="categorie" value=(c)
                                class=(classe_categorie(c)) title={ "Classer dans " (c) " (" (i + 1) ")" }
                                aria-pressed=(if actuelle == Some(*c) { "true" } else { "false" }) {
                                span class={ "pastille " (classe_categorie(c)) } {} (c)
                            }
                        }
                    }
                    @if actuelle == Some("Pubs") {
                        form.pas-pub method="post" action={ "/mail/" (m.id) "/categorie" } {
                            input type="hidden" name="categorie" value="Notifications";
                            input type="hidden" name="retour" value=(ici);
                            button.principal { "Pas une pub" }
                            span.doux { "Le remet dans la boîte de réception. Les prochains mails de cet expéditeur suivront ton choix." }
                        }
                    }
                }
                @if m.html.is_some() {
                    div.outils-corps {
                        @if montrer_texte {
                            a.lien-outil href=(bascule("")) { "Afficher la mise en page" }
                        } @else {
                            @if !images && m.html.as_deref().is_some_and(images_distantes) {
                                span.doux { "Images distantes bloquées (elles servent souvent à savoir si tu as ouvert le mail)." }
                                a.lien-outil href=(bascule("images=1")) { "Afficher les images" }
                            }
                            a.lien-outil href=(bascule("texte=1")) { "Version texte" }
                        }
                    }
                }
                @if montrer_texte {
                    article.corps-texte { (m.corps) }
                } @else {
                    iframe.corps-html
                        src={ "/mail/" (m.id) "/html" @if images { "?images=1" } }
                        sandbox="allow-popups allow-popups-to-escape-sandbox"
                        referrerpolicy="no-referrer"
                        title="Contenu du mail" {}
                }
            }
        }
    }
}

async fn application(
    pool: &PgPool,
    synchro: &Synchro,
    moi: &Connecte,
    p: &Params,
    ouvert: Option<MailOuvert>,
) -> Result<Markup, Erreur> {
    let barre = charger_barre(pool, moi.id, p).await?;
    let (lignes, suivante) = charger_liste(pool, moi.id, p).await?;
    let titre = match &ouvert {
        Some(m) => format!("{} · Iris", m.objet),
        None => format!("{} · Iris", titre_vue(p.vue())),
    };
    let ok = p.ok.as_deref().filter(|c| CATEGORIES.iter().any(|(_, k)| k == c));
    let ici = match &ouvert {
        Some(m) => p.url_mail(m.id),
        None => p.url_liste(p.page()),
    };
    Ok(document(&titre, html! {
        div #app .app.ouvert[ouvert.is_some()] {
            (barre_laterale(moi, p, &barre, synchro, &ici))
            (colonne_liste(p, &lignes, suivante, ouvert.as_ref().map(|m| m.id), barre.boites.len() > 1))
            @match &ouvert {
                Some(m) => (colonne_lecture(p, m)),
                None => (vide_lecture()),
            }
            @if let Some(c) = ok {
                div.toast role="status" { "Classé dans " strong { (c) } }
            }
        }
    }))
}

// ---------- Pages ----------

pub async fn boite(
    State(pool): State<PgPool>,
    State(synchro): State<Arc<Synchro>>,
    moi: Connecte,
    Query(p): Query<Params>,
) -> Result<Markup, Erreur> {
    application(&pool, &synchro, &moi, &p, None).await
}

#[derive(Deserialize)]
pub struct SynchroForm {
    retour: Option<String>,
    /// « 1 » : allumer le PC pour trier tout de suite (confirmé par l'Utilisateur).
    allumer: Option<String>,
}

pub async fn lancer_synchro(
    State(pool): State<PgPool>,
    State(synchro): State<Arc<Synchro>>,
    _moi: Connecte,
    Form(f): Form<SynchroForm>,
) -> Redirect {
    synchro.lancer(pool, "bouton", f.allumer.as_deref() == Some("1"));
    Redirect::to(&retour_sur(f.retour.as_deref(), "/"))
}

pub async fn etat_synchro(State(synchro): State<Arc<Synchro>>, _moi: Connecte) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")],
        format!("{{\"en_cours\":{}}}", synchro.en_cours()),
    )
        .into_response()
}

type LigneMail = (
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<f32>,
    Option<String>,
    String,
);

pub async fn lire(
    State(pool): State<PgPool>,
    State(synchro): State<Arc<Synchro>>,
    moi: Connecte,
    Path(id): Path<i64>,
    Query(p): Query<Params>,
) -> Result<Markup, Erreur> {
    let mail: Option<LigneMail> = sqlx::query_as(
        "SELECT m.expediteur_nom, m.expediteur_adresse, m.objet, m.corps_texte, m.corps_html, m.date_envoi,
                m.categorie, m.confiance, c.categorie, b.adresse
         FROM mail m JOIN boite_mail b ON b.id = m.boite_mail_id
         LEFT JOIN correction c ON c.mail_id = m.id
         WHERE m.id = $1 AND b.utilisateur_id = $2",
    )
    .bind(id)
    .bind(moi.id)
    .fetch_optional(&pool)
    .await
    .map_err(err500)?;
    // Un mail d'un autre Utilisateur répond exactement comme un mail inexistant.
    let Some((nom, adresse, objet, corps, html, date, ia, confiance, correction, boite)) = mail else {
        return Err((StatusCode::NOT_FOUND, "Mail introuvable".into()));
    };
    // Ouvrir un mail le marque comme lu ; ce choix prime ensuite sur l'état chez le fournisseur.
    sqlx::query("UPDATE mail SET lu = true, lu_force = true WHERE id = $1 AND NOT lu")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(err500)?;
    let m = MailOuvert { id, nom, adresse, objet, corps, html, date, ia, confiance, correction, boite };
    application(&pool, &synchro, &moi, &p, Some(m)).await
}

#[derive(Deserialize)]
pub struct LuForm {
    lu: String,
    retour: Option<String>,
}

pub async fn marquer_lu(
    State(pool): State<PgPool>,
    moi: Connecte,
    Path(id): Path<i64>,
    Form(f): Form<LuForm>,
) -> Result<Redirect, Erreur> {
    let n = sqlx::query(
        "UPDATE mail m SET lu = $3, lu_force = true FROM boite_mail b
         WHERE m.id = $1 AND b.id = m.boite_mail_id AND b.utilisateur_id = $2",
    )
    .bind(id)
    .bind(moi.id)
    .bind(f.lu == "1")
    .execute(&pool)
    .await
    .map_err(err500)?
    .rows_affected();
    if n == 0 {
        return Err((StatusCode::NOT_FOUND, "Mail introuvable".into()));
    }
    Ok(Redirect::to(&retour_sur(f.retour.as_deref(), "/")))
}

/// Contenu HTML d'un mail, servi à part pour être isolé : la politique de sécurité interdit
/// scripts, formulaires et (sauf demande) toute ressource distante ; l'iframe est en sandbox.
pub async fn corps_html(
    State(pool): State<PgPool>,
    moi: Connecte,
    Path(id): Path<i64>,
    Query(p): Query<Params>,
) -> Result<Response, Erreur> {
    let html: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT m.corps_html FROM mail m JOIN boite_mail b ON b.id = m.boite_mail_id
         WHERE m.id = $1 AND b.utilisateur_id = $2",
    )
    .bind(id)
    .bind(moi.id)
    .fetch_optional(&pool)
    .await
    .map_err(err500)?;
    let Some((Some(html),)) = html else {
        return Err((StatusCode::NOT_FOUND, "Mail introuvable".into()));
    };
    let images = if p.images.is_some() { " https: http:" } else { "" };
    let csp = format!(
        "default-src 'none'; img-src data: cid:{images}; style-src 'unsafe-inline'{images}; font-src data:{images}; \
         form-action 'none'; frame-ancestors 'self'; sandbox allow-popups allow-popups-to-escape-sandbox"
    );
    let entete = r#"<meta charset="utf-8"><meta name="referrer" content="no-referrer"><base target="_blank"><style>html{background:#fff;color:#1f1f1f}body{margin:0;padding:20px 24px;font:15px/1.5 system-ui,-apple-system,sans-serif;overflow-wrap:anywhere}img{max-width:100%;height:auto}table{max-width:100%!important}</style>"#;
    Ok((
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (header::CONTENT_SECURITY_POLICY, csp),
            (header::REFERRER_POLICY, "no-referrer".into()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
            (header::CACHE_CONTROL, "private, max-age=300".into()),
        ],
        format!("{entete}{html}"),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct CorrectionForm {
    categorie: String,
    retour: Option<String>,
}

pub async fn corriger(
    State(pool): State<PgPool>,
    moi: Connecte,
    Path(id): Path<i64>,
    Form(f): Form<CorrectionForm>,
) -> Result<Redirect, Erreur> {
    if !CATEGORIES.iter().any(|(_, c)| *c == f.categorie) {
        return Err((StatusCode::BAD_REQUEST, "Catégorie inconnue".into()));
    }
    // L'INSERT ne passe que si le mail appartient bien à l'Utilisateur connecté.
    let n = sqlx::query(
        "INSERT INTO correction (mail_id, categorie)
         SELECT m.id, $3 FROM mail m JOIN boite_mail b ON b.id = m.boite_mail_id
         WHERE m.id = $1 AND b.utilisateur_id = $2
         ON CONFLICT (mail_id) DO UPDATE SET categorie = EXCLUDED.categorie, corrige_le = now()",
    )
    .bind(id)
    .bind(moi.id)
    .bind(&f.categorie)
    .execute(&pool)
    .await
    .map_err(err500)?
    .rows_affected();
    if n == 0 {
        return Err((StatusCode::NOT_FOUND, "Mail introuvable".into()));
    }
    let retour = retour_sur(f.retour.as_deref(), &format!("/mail/{id}"));
    let sep = if retour.contains('?') { '&' } else { '?' };
    Ok(Redirect::to(&format!("{retour}{sep}ok={}", urlencode(&f.categorie))))
}

// ---------- Connexion et mot de passe ----------

fn carte(titre: &str, contenu: Markup) -> Markup {
    document(&format!("{titre} · Iris"), html! {
        main.page-carte {
            div.carte {
                div.marque.marque-centre { span.logo-carre { "I" } span { "Iris" } }
                (contenu)
            }
        }
    })
}

fn formulaire_connexion(erreur: Option<&str>) -> Markup {
    carte("Connexion", html! {
        h1 { "Connexion" }
        @if let Some(e) = erreur { p.message.erreur role="alert" { (e) } }
        form.pile method="post" action="/connexion" data-plein {
            label { span { "Identifiant" } input name="identifiant" autocomplete="username" required autofocus; }
            label { span { "Mot de passe" } input type="password" name="mot_de_passe" autocomplete="current-password" required; }
            button.principal.large { "Se connecter" }
        }
    })
}

pub async fn connexion_page() -> Markup {
    formulaire_connexion(None)
}

#[derive(Deserialize)]
pub struct ConnexionForm {
    identifiant: String,
    mot_de_passe: String,
}

pub async fn connexion(State(pool): State<PgPool>, Form(f): Form<ConnexionForm>) -> Result<Response, Erreur> {
    let u: Option<(i64, Option<String>, bool)> =
        sqlx::query_as("SELECT id, mot_de_passe_hash, doit_changer_mdp FROM utilisateur WHERE identifiant = $1")
            .bind(f.identifiant.trim())
            .fetch_optional(&pool)
            .await
            .map_err(err500)?;

    let hash = u.as_ref().and_then(|u| u.1.clone());
    let mdp = f.mot_de_passe.clone();
    // argon2 est volontairement lent : on le sort du fil d'exécution asynchrone.
    let ok = tokio::task::spawn_blocking(move || {
        auth::verifier(&mdp, hash.as_deref().unwrap_or(auth::hash_factice())) && hash.is_some()
    })
    .await
    .map_err(err500)?;

    let Some((id, _, doit_changer)) = u.filter(|_| ok) else {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        return Ok((StatusCode::UNAUTHORIZED, formulaire_connexion(Some("Identifiant ou mot de passe incorrect.")))
            .into_response());
    };
    let cookie = auth::ouvrir_session(&pool, id).await.map_err(err500)?;
    let vers = if doit_changer { "/mot-de-passe" } else { "/" };
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(vers)).into_response())
}

pub async fn deconnexion(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, Erreur> {
    if let Some(j) = auth::jeton_du_cookie(&headers) {
        auth::fermer_session(&pool, &j).await.map_err(err500)?;
    }
    Ok(([(header::SET_COOKIE, auth::cookie_efface())], Redirect::to("/connexion")).into_response())
}

fn formulaire_mdp(provisoire: bool, message: Option<(&str, bool)>) -> Markup {
    carte("Mot de passe", html! {
        @if !provisoire { a.retour-carte href="/" { (PreEscaped(ICONE_RETOUR)) "Retour aux mails" } }
        h1 { @if provisoire { "Choisis ton mot de passe" } @else { "Changer de mot de passe" } }
        @if provisoire { p.doux { "Ton mot de passe actuel est provisoire. Choisis-en un nouveau pour continuer." } }
        @if let Some((m, ok)) = message { p class={ "message " (if ok { "succes" } else { "erreur" }) } role="alert" { (m) } }
        form.pile method="post" action="/mot-de-passe" data-plein {
            label { span { "Mot de passe actuel" } input type="password" name="actuel" autocomplete="current-password" required; }
            label { span { "Nouveau mot de passe" } small.doux { (LONGUEUR_MIN_MDP) " caractères minimum" }
                input type="password" name="nouveau" autocomplete="new-password" minlength=(LONGUEUR_MIN_MDP) required; }
            label { span { "Confirmation" } input type="password" name="confirmation" autocomplete="new-password" required; }
            button.principal.large { "Enregistrer" }
        }
    })
}

pub async fn mdp_page(State(pool): State<PgPool>, ConnecteProvisoire(moi): ConnecteProvisoire) -> Result<Markup, Erreur> {
    let (provisoire,): (bool,) = sqlx::query_as("SELECT doit_changer_mdp FROM utilisateur WHERE id = $1")
        .bind(moi.id)
        .fetch_one(&pool)
        .await
        .map_err(err500)?;
    Ok(formulaire_mdp(provisoire, None))
}

#[derive(Deserialize)]
pub struct MdpForm {
    actuel: String,
    nouveau: String,
    confirmation: String,
}

pub async fn mdp(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    ConnecteProvisoire(moi): ConnecteProvisoire,
    Form(f): Form<MdpForm>,
) -> Result<Response, Erreur> {
    let (hash, provisoire): (Option<String>, bool) =
        sqlx::query_as("SELECT mot_de_passe_hash, doit_changer_mdp FROM utilisateur WHERE id = $1")
            .bind(moi.id)
            .fetch_one(&pool)
            .await
            .map_err(err500)?;
    let refus = |m: &str| Ok((StatusCode::BAD_REQUEST, formulaire_mdp(provisoire, Some((m, false)))).into_response());

    let actuel = f.actuel.clone();
    let ok = tokio::task::spawn_blocking(move || hash.is_some_and(|h| auth::verifier(&actuel, &h)))
        .await
        .map_err(err500)?;
    if !ok {
        return refus("Mot de passe actuel incorrect.");
    }
    if f.nouveau.chars().count() < LONGUEUR_MIN_MDP {
        return refus("Le nouveau mot de passe est trop court.");
    }
    if f.nouveau != f.confirmation {
        return refus("La confirmation ne correspond pas.");
    }
    if f.nouveau == f.actuel {
        return refus("Le nouveau mot de passe doit être différent de l'actuel.");
    }
    let nouveau = f.nouveau.clone();
    let h = tokio::task::spawn_blocking(move || auth::hacher(&nouveau)).await.map_err(err500)?.map_err(err500)?;
    let mut tx = pool.begin().await.map_err(err500)?;
    sqlx::query("UPDATE utilisateur SET mot_de_passe_hash = $2, doit_changer_mdp = false WHERE id = $1")
        .bind(moi.id)
        .bind(h)
        .execute(&mut *tx)
        .await
        .map_err(err500)?;
    // Les autres sessions (autres appareils) sont fermées ; celle-ci reste ouverte.
    let jeton = auth::jeton_du_cookie(&headers).unwrap_or_default();
    sqlx::query("DELETE FROM session WHERE utilisateur_id = $1 AND jeton_sha256 <> sha256(convert_to($2, 'UTF8'))")
        .bind(moi.id)
        .bind(jeton)
        .execute(&mut *tx)
        .await
        .map_err(err500)?;
    tx.commit().await.map_err(err500)?;
    if provisoire {
        return Ok(Redirect::to("/").into_response());
    }
    Ok(formulaire_mdp(false, Some(("Mot de passe changé. Tes autres appareils ont été déconnectés.", true))).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retour_refuse_les_redirections_externes() {
        assert_eq!(retour_sur(Some("/?vue=pubs"), "/"), "/?vue=pubs");
        assert_eq!(retour_sur(Some("//evil.example"), "/"), "/");
        assert_eq!(retour_sur(Some("/\\evil.example"), "/"), "/");
        assert_eq!(retour_sur(Some("https://evil.example"), "/"), "/");
        assert_eq!(retour_sur(None, "/x"), "/x");
    }

    #[test]
    fn urls_de_navigation() {
        let p = Params {
            vue: Some("Factures/Admin".into()),
            boite: Some("2".into()),
            q: Some(" a b ".into()),
            page: Some("2".into()),
            ok: Some("Pubs".into()),
            ..Default::default()
        };
        assert_eq!(p.url_liste(2), "/?vue=Factures%2FAdmin&boite=2&q=a%20b&page=2");
        assert_eq!(p.url_mail(7), "/mail/7?vue=Factures%2FAdmin&boite=2&q=a%20b&page=2");
        assert_eq!(Params::default().url_liste(1), "/");
        // « Toutes les boîtes » envoie boite= vide : ne doit pas planter.
        let vide = Params { boite: Some(String::new()), ..Default::default() };
        assert_eq!(vide.boite(), None);
    }

    #[test]
    fn dates_de_tous_les_mois() {
        // Tous les mois, y compris août (caractère accentué), sur l'année en cours et une autre.
        let annee = Utc::now().with_timezone(&Paris).year();
        for a in [annee, annee - 1] {
            for m in 1..=12 {
                let d = Paris.with_ymd_and_hms(a, m, 15, 12, 0, 0).unwrap().with_timezone(&Utc);
                if d < Utc::now() {
                    assert!(!date_courte(Some(d)).is_empty());
                    assert!(!date_longue(Some(d)).is_empty());
                    assert!(!groupe_date(Some(d)).is_empty());
                }
            }
        }
    }

    #[test]
    fn avatar_initiales() {
        let a = avatar(Some("Marie Dupont"), Some("m@x.fr")).into_string();
        assert!(a.contains(">MD<"));
        let b = avatar(None, Some("no-reply@google.com")).into_string();
        assert!(b.contains(">NR<"));
    }
}

// ---------- Boîtes mail ----------

pub mod boites {
    use super::*;
    use crate::imap_source::ImapConfig;
    use crate::sync;

    const LIEN_MDP_APPLI: &str = "https://myaccount.google.com/apppasswords";

    type LigneBoite = (i64, String, String, Option<String>, Option<DateTime<Utc>>, i64, bool, bool);

    #[derive(Deserialize, Default)]
    pub struct AjoutForm {
        fournisseur: Option<String>,
        adresse: Option<String>,
        mot_de_passe: Option<String>,
        serveur: Option<String>,
        port: Option<String>,
        identifiant: Option<String>,
    }

    #[derive(Deserialize)]
    pub struct PageParams {
        ajoutee: Option<String>,
        retiree: Option<String>,
    }

    fn message_erreur(e: &anyhow::Error, gmail: bool) -> String {
        let brut = format!("{e:#}");
        let b = brut.to_lowercase();
        if crate::imap_source::est_refus_identifiants(e) || b.contains("authenticationfailed") || b.contains("invalid credentials") {
            if gmail {
                "Gmail refuse ce mot de passe. Il faut un mot de passe d'application (16 lettres) créé pour cette adresse précise, pas ton mot de passe Google.".into()
            } else {
                "Le serveur refuse l'identifiant ou le mot de passe. Attention : certains serveurs bloquent ton adresse IP après quelques échecs (5 en 10 minutes pour mail.janny.fr) ; vérifie bien avant de réessayer.".into()
            }
        } else if b.contains("certificate") || b.contains("certificat") || b.contains("tls") {
            "Le certificat du serveur est refusé (auto-signé ou nom incorrect).".into()
        } else if b.contains("connexion tcp") || b.contains("dns") || b.contains("failed to lookup") {
            "Serveur injoignable : vérifie son adresse et son port.".into()
        } else if b.contains("délai") {
            "Le serveur ne répond pas (délai dépassé).".into()
        } else {
            format!("Connexion impossible : {brut}")
        }
    }

    async fn rendre(
        pool: &PgPool,
        moi: &Connecte,
        form: &AjoutForm,
        erreur: Option<&str>,
        succes: Option<String>,
    ) -> Result<Markup, Erreur> {
        let boites: Vec<LigneBoite> = sqlx::query_as(
            "SELECT b.id, b.adresse, b.fournisseur, b.derniere_erreur, b.synchro_le,
                    (SELECT count(*) FROM mail m WHERE m.boite_mail_id = b.id), b.secret_chiffre IS NOT NULL,
                    b.id = (SELECT boite_principale_id FROM utilisateur WHERE id = $1) IS TRUE
             FROM boite_mail b WHERE b.utilisateur_id = $1 ORDER BY b.ajoutee_le, b.adresse",
        )
        .bind(moi.id)
        .fetch_all(pool)
        .await
        .map_err(err500)?;
        let imap = form.fournisseur.as_deref() == Some("imap");
        Ok(document("Boîtes mail · Iris", html! {
            main.page-large {
                a.retour-carte href="/" { (PreEscaped(ICONE_RETOUR)) "Retour aux mails" }
                h1 { "Boîtes mail" }
                @if let Some(s) = &succes { p.message.succes role="status" { (s) } }
                section.panneau {
                    h2 { "Tes boîtes" }
                    @if boites.is_empty() { p.doux { "Aucune boîte pour l'instant." } }
                    ul.boites {
                        @for (id, adresse, fournisseur, erreur, synchro, n, configuree, principale) in &boites {
                            li.boite-ligne {
                                (avatar(None, Some(adresse)))
                                div.boite-infos {
                                    div.boite-adresse {
                                        (adresse)
                                        span.puce.c-aucune { (if fournisseur == "gmail" { "Gmail" } else { "IMAP" }) }
                                        @if *principale { span.puce.c-perso title="Reçoit les rendez-vous dans son agenda" { "★ Principale" } }
                                    }
                                    div.doux {
                                        (n) " mails"
                                        " · "
                                        @if let Some(d) = synchro { "dernière Synchro " (date_courte(Some(*d))) } @else { "jamais synchronisée" }
                                    }
                                    @if !configuree { div.erreur { "Mot de passe manquant : ajoute-la à nouveau ci-dessous." } }
                                    @if let Some(e) = erreur { div.erreur { "Dernière Synchro en échec : " (e) } }
                                }
                                @if !*principale && fournisseur == "gmail" {
                                    form method="post" action={ "/boites/" (id) "/principale" } data-plein {
                                        button.bouton-texte title="Les rendez-vous validés iront dans l'agenda de ce compte Google" { "Définir principale" }
                                    }
                                }
                                a.bouton href={ "/boites/" (id) "/retirer" } data-plein { "Retirer" }
                            }
                        }
                    }
                }
                section.panneau {
                    h2 { "Ajouter une boîte" }
                    p.doux { "La connexion est testée avant d'enregistrer quoi que ce soit. Le mot de passe est stocké chiffré, et la boîte n'est lue qu'en lecture seule." }
                    @if let Some(e) = erreur { p.message.erreur role="alert" { (e) } }
                    form.pile.ajout method="post" action="/boites" data-plein {
                        fieldset.choix-fournisseur {
                            legend { "Type" }
                            label { input type="radio" name="fournisseur" value="gmail" checked[!imap]; span { "Gmail" } }
                            label { input type="radio" name="fournisseur" value="imap" checked[imap]; span { "Autre serveur (IMAP)" } }
                        }
                        div.aide-gmail {
                            strong { "Pour une adresse Gmail :" }
                            ol {
                                li { "Active la validation en deux étapes sur ce compte Google." }
                                li { "Ouvre " a href=(LIEN_MDP_APPLI) target="_blank" rel="noopener noreferrer" { "la page des mots de passe d'application" } " en étant connecté avec cette adresse (vérifie l'avatar en haut à droite)." }
                                li { "Crée un mot de passe nommé « Mails » et colle les 16 lettres ci-dessous." }
                            }
                        }
                        label { span { "Adresse mail" } input type="email" name="adresse" value=(form.adresse.as_deref().unwrap_or("")) required autocomplete="off"; }
                        label { span { "Mot de passe" } small.doux.indice-gmail { "Gmail : mot de passe d'application (les espaces sont acceptés)" }
                            input type="password" name="mot_de_passe" required autocomplete="new-password"; }
                        div.champs-imap {
                            label { span { "Serveur IMAP" } input name="serveur" value=(form.serveur.as_deref().unwrap_or("")) placeholder="ex. serveur.tailnet-xxxx.ts.net"; }
                            label { span { "Port" } input name="port" value=(form.port.as_deref().unwrap_or("993")) inputmode="numeric"; }
                            label { span { "Identifiant" } small.doux { "si différent de l'adresse" } input name="identifiant" value=(form.identifiant.as_deref().unwrap_or("")) autocomplete="off"; }
                        }
                        button.principal { "Tester et ajouter" }
                    }
                }
            }
        }))
    }

    pub async fn page(State(pool): State<PgPool>, moi: Connecte, Query(p): Query<PageParams>) -> Result<Markup, Erreur> {
        let succes = p
            .ajoutee
            .map(|a| format!("{a} est ajoutée. Une Synchro a démarré pour récupérer ses mails (la première peut prendre plusieurs minutes)."))
            .or(p.retiree.map(|a| format!("{a} est retirée de l'appli. Rien n'a été supprimé chez le fournisseur.")));
        rendre(&pool, &moi, &AjoutForm::default(), None, succes).await
    }

    pub async fn ajouter(
        State(pool): State<PgPool>,
        State(synchro): State<Arc<Synchro>>,
        moi: Connecte,
        Form(f): Form<AjoutForm>,
    ) -> Result<Response, Erreur> {
        let refus = |m: String, f: &AjoutForm| {
            let pool = pool.clone();
            let moi = Connecte { id: moi.id, identifiant: moi.identifiant.clone() };
            let f = AjoutForm {
                fournisseur: f.fournisseur.clone(),
                adresse: f.adresse.clone(),
                mot_de_passe: None,
                serveur: f.serveur.clone(),
                port: f.port.clone(),
                identifiant: f.identifiant.clone(),
            };
            async move {
                Ok::<Response, Erreur>(
                    (StatusCode::BAD_REQUEST, rendre(&pool, &moi, &f, Some(&m), None).await?).into_response(),
                )
            }
        };
        let gmail = f.fournisseur.as_deref() != Some("imap");
        let adresse = f.adresse.as_deref().unwrap_or("").trim().to_lowercase();
        let mdp = f.mot_de_passe.as_deref().unwrap_or("").trim().to_string();
        if !adresse.contains('@') || mdp.is_empty() {
            return refus("Renseigne l'adresse et le mot de passe.".into(), &f).await;
        }
        let cfg = if gmail {
            if !adresse.ends_with("@gmail.com") && !adresse.ends_with("@googlemail.com") {
                return refus("Ce n'est pas une adresse Gmail : choisis « Autre serveur (IMAP) ».".into(), &f).await;
            }
            ImapConfig { host: "imap.gmail.com".into(), port: 993, user: adresse.clone(), password: mdp.replace(' ', "") }
        } else {
            let serveur = f.serveur.as_deref().unwrap_or("").trim().to_lowercase();
            let Ok(port) = f.port.as_deref().unwrap_or("993").trim().parse::<u16>() else {
                return refus("Le port doit être un nombre (993 en général).".into(), &f).await;
            };
            if serveur.is_empty() {
                return refus("Renseigne l'adresse du serveur IMAP.".into(), &f).await;
            }
            let identifiant = f.identifiant.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&adresse).to_string();
            ImapConfig { host: serveur, port, user: identifiant, password: mdp }
        };

        let test = tokio::time::timeout(std::time::Duration::from_secs(20), sync::tester_connexion(&cfg)).await;
        let test = match test {
            Ok(r) => r,
            Err(_) => Err(anyhow::anyhow!("délai dépassé")),
        };
        if let Err(e) = test {
            return refus(message_erreur(&e, gmail), &f).await;
        }
        let fournisseur = if gmail { "gmail" } else { "imap" };
        if let Err(e) = sync::enregistrer_boite(&pool, moi.id, &adresse, fournisseur, &cfg).await {
            return refus(format!("Impossible d'enregistrer : {e:#}"), &f).await;
        }
        synchro.lancer(pool.clone(), "nouvelle boîte", false);
        Ok(Redirect::to(&format!("/boites?ajoutee={}", urlencode(&adresse))).into_response())
    }

    pub async fn confirmer_retrait(
        State(pool): State<PgPool>,
        moi: Connecte,
        Path(id): Path<i64>,
    ) -> Result<Markup, Erreur> {
        let b: Option<(String, i64, i64)> = sqlx::query_as(
            "SELECT b.adresse, (SELECT count(*) FROM mail m WHERE m.boite_mail_id = b.id),
                    (SELECT count(*) FROM correction c JOIN mail m ON m.id = c.mail_id WHERE m.boite_mail_id = b.id)
             FROM boite_mail b WHERE b.id = $1 AND b.utilisateur_id = $2",
        )
        .bind(id)
        .bind(moi.id)
        .fetch_optional(&pool)
        .await
        .map_err(err500)?;
        let Some((adresse, mails, corrections)) = b else {
            return Err((StatusCode::NOT_FOUND, "Boîte introuvable".into()));
        };
        Ok(carte("Retirer une boîte", html! {
            h1 { "Retirer " (adresse) " ?" }
            p { "L'appli oubliera cette boîte : ses " strong { (mails) " mails copiés" } " et "
                strong { (corrections) " Corrections" } " seront supprimés de l'appli." }
            p.doux { "Rien n'est supprimé chez le fournisseur : tes mails restent dans ta boîte. Tu pourras la rajouter plus tard (il faudra refaire les Corrections)." }
            form.pile method="post" action={ "/boites/" (id) "/retirer" } data-plein {
                button.principal.large.danger { "Retirer la boîte" }
                a.bouton.large href="/boites" { "Annuler" }
            }
        }))
    }

    pub async fn retirer(State(pool): State<PgPool>, moi: Connecte, Path(id): Path<i64>) -> Result<Redirect, Erreur> {
        let adresse: Option<(String,)> =
            sqlx::query_as("DELETE FROM boite_mail WHERE id = $1 AND utilisateur_id = $2 RETURNING adresse")
                .bind(id)
                .bind(moi.id)
                .fetch_optional(&pool)
                .await
                .map_err(err500)?;
        let Some((adresse,)) = adresse else {
            return Err((StatusCode::NOT_FOUND, "Boîte introuvable".into()));
        };
        Ok(Redirect::to(&format!("/boites?retiree={}", urlencode(&adresse))))
    }
}

// ---------- Organisation : Bloc-notes et Rendez-vous ----------

pub mod organisation {
    use super::*;
    use chrono::NaiveDate;

    /// Page à une seule grande colonne, avec la barre latérale habituelle.
    async fn page_outil(
        pool: &PgPool,
        synchro: &Synchro,
        moi: &Connecte,
        vue: &str,
        titre: &str,
        ici: &str,
        contenu: Markup,
    ) -> Result<Markup, Erreur> {
        let p = Params { vue: Some(vue.into()), ..Default::default() };
        let barre = charger_barre(pool, moi.id, &Params::default()).await?;
        Ok(document(&format!("{titre} · Iris"), html! {
            div #app .app.app-outil {
                (barre_laterale(moi, &p, &barre, synchro, ici))
                section.col-outil { div.outil { (contenu) } }
            }
        }))
    }

    fn quand_rdv(debut: DateTime<Utc>, fin: Option<DateTime<Utc>>, journee: bool) -> String {
        let l = debut.with_timezone(&Paris);
        let jour = format!(
            "{} {} {}",
            ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"][l.weekday().num_days_from_monday() as usize],
            l.day(),
            MOIS[l.month0() as usize]
        );
        if journee {
            return format!("{jour} (journée)");
        }
        match fin {
            Some(f) => format!("{jour}, {} – {}", l.format("%H:%M"), f.with_timezone(&Paris).format("%H:%M")),
            None => format!("{jour} à {}", l.format("%H:%M")),
        }
    }

    fn echeance_lisible(j: NaiveDate) -> (String, &'static str) {
        let auj = Utc::now().with_timezone(&Paris).date_naive();
        let ecart = (j - auj).num_days();
        let texte = match ecart {
            ..=-1 => format!("en retard ({})", j.format("%d/%m")),
            0 => "aujourd'hui".into(),
            1 => "demain".into(),
            2..=6 => format!("{} {}", ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."][j.weekday().num_days_from_monday() as usize], j.format("%d/%m")),
            _ => j.format("%d/%m/%Y").to_string(),
        };
        let classe = match ecart {
            ..=-1 => "echeance retard",
            0..=1 => "echeance proche",
            _ => "echeance",
        };
        (texte, classe)
    }

    // ----- Bloc-notes -----

    type LigneTache = (i64, String, Option<NaiveDate>, bool, String, Option<i64>, Option<String>, Option<String>, bool);

    /// Colonnes ajoutées aux requêtes des Tâches et Rendez-vous (mail `m`, Utilisateur `$1`) : le domaine
    /// de l'expéditeur, et s'il s'agit du premier mail reçu de ce domaine. Une arnaque vient presque
    /// toujours d'un domaine jamais vu ; « expéditeur inconnu » (jamais écrit) ne distinguerait rien,
    /// car presque toutes les Tâches viennent de mails automatiques (27 sur 28 le 30/11/2026).
    /// (Macro et non constante : sqlx n'accepte que des requêtes fixes, assemblées ici par `concat!`.)
    macro_rules! colonnes_provenance {
        () => {
            "split_part(lower(m.expediteur_adresse), '@', 2),
        m.id IS NOT NULL AND NOT EXISTS (
            SELECT 1 FROM mail m2 JOIN boite_mail b2 ON b2.id = m2.boite_mail_id
            WHERE b2.utilisateur_id = $1 AND m2.id <> m.id
              AND split_part(lower(m2.expediteur_adresse), '@', 2) = split_part(lower(m.expediteur_adresse), '@', 2)
              AND m2.date_envoi < coalesce(m.date_envoi, now()))"
        };
    }

    /// D'où vient une Tâche ou un Rendez-vous repéré par l'IA : lien vers le mail, domaine de
    /// l'expéditeur, et avertissement si ce domaine n'avait jamais écrit. Un mail peut glisser une
    /// fausse demande (« payer une amende ») que l'IA recopie : il faut pouvoir le voir d'un coup d'œil.
    fn provenance(classe: &str, mail_id: i64, objet: &str, domaine: Option<&str>, nouveau: bool) -> Markup {
        html! {
            a class=(classe) href={ "/mail/" (mail_id) } {
                "✉ " (objet)
                @if let Some(d) = domaine.filter(|d| !d.is_empty()) { span.provenance-domaine { " · " (d) } }
            }
            @if nouveau {
                span.puce.nouvel-expediteur title="Premier mail reçu de ce domaine. Vérifie le mail avant de payer, de cliquer sur un lien ou de donner une information." {
                    "⚠ nouvel expéditeur"
                }
            }
        }
    }

    pub async fn taches(
        State(pool): State<PgPool>,
        State(synchro): State<Arc<Synchro>>,
        moi: Connecte,
    ) -> Result<Markup, Erreur> {
        let lignes: Vec<LigneTache> = sqlx::query_as(concat!(
            "SELECT t.id, t.titre, t.echeance, t.faite, t.origine, t.mail_id, m.objet, ",
            colonnes_provenance!(),
            " FROM tache t LEFT JOIN mail m ON m.id = t.mail_id
             WHERE t.utilisateur_id = $1 AND (NOT t.faite OR t.faite_le > now() - interval '7 days')
             ORDER BY t.faite, t.echeance NULLS LAST, t.cree_le DESC"
        ))
        .bind(moi.id)
        .fetch_all(&pool)
        .await
        .map_err(err500)?;
        let ouvertes = lignes.iter().filter(|l| !l.3).count();
        let contenu = html! {
            header.outil-entete {
                h1 { "Bloc-notes" }
                p.doux { "Les tâches repérées par Qwen dans tes mails s'ajoutent ici toutes seules. Tu peux aussi en noter à la main." }
            }
            form.ajout-tache method="post" action="/taches" {
                input name="titre" placeholder="Nouvelle tâche…" required autocomplete="off" aria-label="Nouvelle tâche";
                input type="date" name="echeance" aria-label="Échéance";
                button.principal { "Ajouter" }
            }
            @if lignes.is_empty() {
                div.vide { "Rien à faire pour l'instant." }
            }
            @if ouvertes == 0 && !lignes.is_empty() { p.doux.centre { "Tout est fait 🎉" } }
            ul.taches {
                @for (id, titre, echeance, faite, origine, mail_id, objet, domaine, nouveau) in &lignes {
                    li.tache.faite[*faite] {
                        form method="post" action={ "/taches/" (id) "/faite" } {
                            input type="hidden" name="faite" value=(if *faite { "0" } else { "1" });
                            button.case aria-label=(if *faite { "Marquer à faire" } else { "Marquer faite" }) aria-pressed=(faite.to_string()) {}
                        }
                        div.tache-corps {
                            div.tache-titre { (titre) }
                            div.tache-meta {
                                @if let Some(j) = echeance {
                                    @let (texte, classe) = echeance_lisible(*j);
                                    span class=(classe) { (texte) }
                                }
                                @if let (Some(mid), Some(o)) = (mail_id, objet) {
                                    (provenance("", *mid, o, domaine.as_deref(), *nouveau))
                                } @else if origine == "manuelle" {
                                    span.doux { "ajoutée à la main" }
                                }
                            }
                        }
                        form method="post" action={ "/taches/" (id) "/supprimer" } {
                            button.bouton-icone.supprimer aria-label="Supprimer la tâche" title="Supprimer" { "×" }
                        }
                    }
                }
            }
        };
        page_outil(&pool, &synchro, &moi, "@taches", "Bloc-notes", "/taches", contenu).await
    }

    #[derive(Deserialize)]
    pub struct NouvelleTache {
        titre: String,
        echeance: Option<String>,
    }

    pub async fn ajouter_tache(
        State(pool): State<PgPool>,
        moi: Connecte,
        Form(f): Form<NouvelleTache>,
    ) -> Result<Redirect, Erreur> {
        let titre: String = f.titre.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
        if titre.is_empty() {
            return Err((StatusCode::BAD_REQUEST, "Titre vide".into()));
        }
        let echeance = f.echeance.as_deref().and_then(|e| NaiveDate::parse_from_str(e, "%Y-%m-%d").ok());
        sqlx::query("INSERT INTO tache (utilisateur_id, titre, echeance, origine) VALUES ($1, $2, $3, 'manuelle')")
            .bind(moi.id)
            .bind(titre)
            .bind(echeance)
            .execute(&pool)
            .await
            .map_err(err500)?;
        Ok(Redirect::to("/taches"))
    }

    #[derive(Deserialize)]
    pub struct FaiteForm {
        faite: String,
    }

    pub async fn cocher(
        State(pool): State<PgPool>,
        moi: Connecte,
        Path(id): Path<i64>,
        Form(f): Form<FaiteForm>,
    ) -> Result<Redirect, Erreur> {
        sqlx::query(
            "UPDATE tache SET faite = $3, faite_le = CASE WHEN $3 THEN now() END WHERE id = $1 AND utilisateur_id = $2",
        )
        .bind(id)
        .bind(moi.id)
        .bind(f.faite == "1")
        .execute(&pool)
        .await
        .map_err(err500)?;
        Ok(Redirect::to("/taches"))
    }

    pub async fn supprimer_tache(
        State(pool): State<PgPool>,
        moi: Connecte,
        Path(id): Path<i64>,
    ) -> Result<Redirect, Erreur> {
        sqlx::query("DELETE FROM tache WHERE id = $1 AND utilisateur_id = $2")
            .bind(id)
            .bind(moi.id)
            .execute(&pool)
            .await
            .map_err(err500)?;
        Ok(Redirect::to("/taches"))
    }

    // ----- Rendez-vous -----

    type LigneRdv = (
        i64,
        String,
        DateTime<Utc>,
        Option<DateTime<Utc>>,
        bool,
        Option<String>,
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    );

    #[derive(Deserialize)]
    pub struct RdvParams {
        envoye: Option<String>,
        google: Option<String>,
    }

    pub async fn rendez_vous(
        State(pool): State<PgPool>,
        State(synchro): State<Arc<Synchro>>,
        moi: Connecte,
        Query(q): Query<RdvParams>,
    ) -> Result<Markup, Erreur> {
        let lignes: Vec<LigneRdv> = sqlx::query_as(concat!(
            "SELECT r.id, r.titre, r.debut, r.fin, r.journee_entiere, r.lieu, r.statut, r.erreur, r.mail_id, m.objet,
                    r.lien_agenda, ",
            colonnes_provenance!(),
            " FROM rendez_vous r LEFT JOIN mail m ON m.id = r.mail_id
             WHERE r.utilisateur_id = $1 AND r.statut <> 'ignore'
               AND r.debut > now() - interval '1 day'
             ORDER BY r.debut"
        ))
        .bind(moi.id)
        .fetch_all(&pool)
        .await
        .map_err(err500)?;
        let principale: Option<(String,)> = sqlx::query_as(
            "SELECT b.adresse FROM utilisateur u JOIN boite_mail b ON b.id = u.boite_principale_id WHERE u.id = $1",
        )
        .bind(moi.id)
        .fetch_optional(&pool)
        .await
        .map_err(err500)?;
        let google = crate::google::compte_connecte(&pool, moi.id).await.map_err(err500)?;
        let google_configure = crate::google::Config::depuis_env().is_some();
        let (a_valider, autres): (Vec<_>, Vec<_>) = lignes.iter().partition(|l| l.6 == "suggere" || l.6 == "echec");

        let carte_rdv = |l: &LigneRdv, actions: bool| {
            let (id, titre, debut, fin, journee, lieu, statut, erreur, mail_id, objet, lien, domaine, nouveau) = l;
            html! {
                li.rdv {
                    div.rdv-date {
                        span.rdv-jour { (debut.with_timezone(&Paris).day()) }
                        span.rdv-mois { (MOIS_COURTS[debut.with_timezone(&Paris).month0() as usize]) }
                    }
                    div.rdv-corps {
                        div.rdv-titre { (titre) }
                        div.doux { (quand_rdv(*debut, *fin, *journee)) @if let Some(l) = lieu { " · " (l) } }
                        @if let (Some(mid), Some(o)) = (mail_id, objet) {
                            div.rdv-provenance { (provenance("rdv-source", *mid, o, domaine.as_deref(), *nouveau)) }
                        }
                        @if statut == "echec" { div.erreur { "Envoi échoué : " (erreur.as_deref().unwrap_or("")) } }
                    }
                    @if actions {
                        div.rdv-actions {
                            form method="post" action={ "/rendez-vous/" (id) "/accepter" } {
                                button.principal disabled[principale.is_none() && google.is_none()] { "Ajouter à l'agenda" }
                            }
                            form method="post" action={ "/rendez-vous/" (id) "/ignorer" } { button.bouton-texte { "Ignorer" } }
                        }
                    } @else if let Some(lien) = lien {
                        a.puce.c-factures href=(lien) target="_blank" rel="noopener" { "Voir dans l'agenda ↗" }
                    } @else {
                        span.puce.c-factures { "Invitation envoyée" }
                    }
                }
            }
        };

        let contenu = html! {
            header.outil-entete {
                h1 { "Rendez-vous" }
                p.doux { "Qwen repère les rendez-vous dans tes mails et te les propose. Ceux que tu valides vont dans ton Google Agenda." }
            }
            @match q.envoye.as_deref() {
                Some("agenda") => p.message.succes role="status" { "Ajouté à Google Agenda." },
                Some(_) => p.message.succes role="status" { "Invitation envoyée par mail : accepte-la dans Gmail pour l'ajouter à l'agenda." },
                None => {},
            }
            @match q.google.as_deref() {
                Some("connecte") => p.message.succes role="status" { "Google Agenda est connecté : les rendez-vous validés y seront ajoutés directement." },
                Some("deconnecte") => p.message.succes role="status" { "Google Agenda est déconnecté." },
                Some("config") => p.message.erreur { "Il manque GOOGLE_CLIENT_ID et GOOGLE_CLIENT_SECRET dans .env (voir docs/google-agenda.md)." },
                Some(_) => p.message.erreur { "La connexion à Google Agenda a échoué ; réessaie." },
                None => {},
            }
            section.panneau.google-agenda {
                h2 { "Google Agenda" }
                @if let Some(compte) = &google {
                    p.doux { "Connecté : " strong { (compte) } ". Les rendez-vous validés y sont créés directement." }
                    form method="post" action="/google/deconnecter" { button.bouton-texte { "Déconnecter" } }
                } @else {
                    p.doux {
                        "Non connecté : les rendez-vous validés partent en invitation par mail à "
                        @if let Some((a,)) = &principale { strong { (a) } } @else { "ton adresse principale" }
                        ", à accepter dans Gmail. Connecte Google Agenda pour qu'ils s'ajoutent tout seuls."
                    }
                    @if google_configure {
                        a.bouton.principal href="/google/connexion" data-plein { "Connecter Google Agenda" }
                    } @else {
                        p.doux { "Ajoute d'abord GOOGLE_CLIENT_ID et GOOGLE_CLIENT_SECRET dans .env (voir docs/google-agenda.md)." }
                    }
                }
            }
            @if principale.is_none() && google.is_none() {
                p.message.erreur { "Choisis d'abord ton adresse principale sur la page " a href="/boites" data-plein { "Boîtes mail" } "." }
            }
            section.panneau {
                h2 { "À valider" }
                @if a_valider.is_empty() { p.doux { "Aucune suggestion en attente." } }
                ul.rdvs { @for l in &a_valider { (carte_rdv(l, true)) } }
            }
            @if !autres.is_empty() {
                section.panneau {
                    h2 { "Déjà dans l'agenda" }
                    ul.rdvs { @for l in &autres { (carte_rdv(l, false)) } }
                }
            }
        };
        page_outil(&pool, &synchro, &moi, "@rdv", "Rendez-vous", "/rendez-vous", contenu).await
    }

    pub async fn accepter(State(pool): State<PgPool>, moi: Connecte, Path(id): Path<i64>) -> Result<Redirect, Erreur> {
        match crate::agenda::envoyer(&pool, moi.id, id).await {
            Ok(envoi) => {
                let (lien, retour) = match envoi {
                    crate::agenda::Envoi::Agenda(l) => (Some(l), "/rendez-vous?envoye=agenda"),
                    crate::agenda::Envoi::Invitation => (None, "/rendez-vous?envoye=invitation"),
                };
                sqlx::query(
                    "UPDATE rendez_vous SET statut = 'envoye', envoye_le = now(), erreur = NULL, lien_agenda = $3
                     WHERE id = $1 AND utilisateur_id = $2",
                )
                .bind(id)
                .bind(moi.id)
                .bind(lien)
                .execute(&pool)
                .await
                .map_err(err500)?;
                Ok(Redirect::to(retour))
            }
            Err(e) => {
                eprintln!("envoi du rendez-vous {id} : {e:#}");
                sqlx::query("UPDATE rendez_vous SET statut = 'echec', erreur = $3 WHERE id = $1 AND utilisateur_id = $2")
                    .bind(id)
                    .bind(moi.id)
                    .bind(format!("{e:#}"))
                    .execute(&pool)
                    .await
                    .map_err(err500)?;
                Ok(Redirect::to("/rendez-vous"))
            }
        }
    }

    pub async fn ignorer(State(pool): State<PgPool>, moi: Connecte, Path(id): Path<i64>) -> Result<Redirect, Erreur> {
        sqlx::query("UPDATE rendez_vous SET statut = 'ignore' WHERE id = $1 AND utilisateur_id = $2 AND statut <> 'envoye'")
            .bind(id)
            .bind(moi.id)
            .execute(&pool)
            .await
            .map_err(err500)?;
        Ok(Redirect::to("/rendez-vous"))
    }

    // ----- Connexion à Google Agenda -----

    pub async fn connecter_google(State(pool): State<PgPool>, moi: Connecte) -> Result<Redirect, Erreur> {
        let Some(cfg) = crate::google::Config::depuis_env() else {
            return Ok(Redirect::to("/rendez-vous?google=config"));
        };
        let url = crate::google::url_autorisation(&pool, &cfg, moi.id).await.map_err(err500)?;
        Ok(Redirect::to(&url))
    }

    #[derive(Deserialize)]
    pub struct RetourGoogle {
        code: Option<String>,
        state: Option<String>,
    }

    /// Retour depuis Google. Sans session : le cookie SameSite=Strict n'est pas envoyé sur cette
    /// navigation venue d'un autre site ; c'est la demande enregistrée (`state`) qui désigne
    /// l'Utilisateur. On répond par une page qui renvoie vers l'appli, pour que le cookie revienne.
    pub async fn retour_google(State(pool): State<PgPool>, Query(r): Query<RetourGoogle>) -> Markup {
        let issue = match (crate::google::Config::depuis_env(), r.code, r.state) {
            (Some(cfg), Some(code), Some(etat)) => crate::google::terminer_autorisation(&pool, &cfg, &etat, &code).await,
            (None, ..) => Err(anyhow::anyhow!("configuration Google absente")),
            _ => Err(anyhow::anyhow!("autorisation refusée ou annulée")),
        };
        let (cible, message) = match &issue {
            Ok(compte) => ("/rendez-vous?google=connecte", format!("Google Agenda connecté ({compte}).")),
            Err(e) => {
                eprintln!("connexion Google Agenda : {e:#}");
                ("/rendez-vous?google=echec", format!("Connexion à Google Agenda impossible : {e:#}"))
            }
        };
        html! {
            (DOCTYPE)
            html lang="fr" {
                head {
                    meta charset="utf-8";
                    meta http-equiv="refresh" content={ "2;url=" (cible) };
                    title { "Google Agenda" }
                    link rel="stylesheet" href="/style.css";
                }
                body { main.page-retour { p { (message) } p { a href=(cible) { "Retour aux rendez-vous" } } } }
            }
        }
    }

    pub async fn deconnecter_google(State(pool): State<PgPool>, moi: Connecte) -> Result<Redirect, Erreur> {
        crate::google::deconnecter(&pool, moi.id).await.map_err(err500)?;
        Ok(Redirect::to("/rendez-vous?google=deconnecte"))
    }

    // ----- Adresse principale -----

    pub async fn definir_principale(
        State(pool): State<PgPool>,
        moi: Connecte,
        Path(id): Path<i64>,
    ) -> Result<Redirect, Erreur> {
        let n = sqlx::query(
            "UPDATE utilisateur SET boite_principale_id = $2
             WHERE id = $1 AND EXISTS (SELECT 1 FROM boite_mail WHERE id = $2 AND utilisateur_id = $1)",
        )
        .bind(moi.id)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(err500)?
        .rows_affected();
        if n == 0 {
            return Err((StatusCode::NOT_FOUND, "Boîte introuvable".into()));
        }
        Ok(Redirect::to("/boites"))
    }
}
