//! Mesure du tri face aux Corrections de l'Utilisateur. N'écrit rien en base.

use std::collections::BTreeMap;
use std::time::Instant;

use anyhow::Result;
use sqlx::PgPool;

use crate::classifier::{CATEGORIES, Classifier};
use crate::contexte;
use crate::mail::{HeaderSignals, Mail};

type Ligne = (i64, Option<String>, Option<String>, String, String, bool, String);

pub async fn run(pool: &PgPool, classifier: &Classifier, details: bool) -> Result<()> {
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT m.id, m.expediteur_nom, m.expediteur_adresse, m.objet, m.corps_texte, m.signal_masse, c.categorie
         FROM correction c JOIN mail m ON m.id = c.mail_id ORDER BY m.id",
    )
    .fetch_all(pool)
    .await?;
    eprintln!("{} mails corrigés à évaluer…", lignes.len());

    let mut justes = 0;
    let mut confusion: BTreeMap<(String, &str), usize> = BTreeMap::new();
    let mut fausses_pubs = Vec::new();
    let mut pubs_manquees = 0;
    let mut sauvees = Vec::new();
    let mut erreurs = Vec::new();
    let mut avec_exemples = 0;
    let mut par_memoire = (0, 0);
    let debut = Instant::now();

    for (id, nom, adresse, objet, corps, masse, verite) in &lignes {
        let mail = Mail {
            message_id: None,
            from_name: nom.clone(),
            from_address: adresse.clone(),
            subject: objet.clone(),
            sent_at: None,
            body: corps.clone(),
            html: None,
            de_l_appli: false,
            signals: HeaderSignals { list_unsubscribe: *masse, ..Default::default() },
        };
        let ctx = contexte::charger(pool, *id).await?;
        if !ctx.exemples.is_empty() {
            avec_exemples += 1;
        }
        let v = match classifier.classify(&mail, &ctx).await {
            Ok(v) => v,
            Err(e) => {
                erreurs.push(format!("{objet} : {e:#}"));
                continue;
            }
        };
        *confusion.entry((verite.clone(), v.categorie)).or_default() += 1;
        if v.memoire {
            par_memoire.0 += 1;
            if v.categorie == verite {
                par_memoire.1 += 1;
            }
        }
        if v.categorie == verite {
            justes += 1;
        }
        if v.categorie == "Pubs" && verite != "Pubs" {
            fausses_pubs.push(format!("{} — {objet} (toi : {verite})", mail.from_display()));
        }
        if verite == "Pubs" && v.categorie != "Pubs" {
            pubs_manquees += 1;
        }
        if let Some(r) = v.garde_fou {
            sauvees.push(format!("« {r} » — {objet} (toi : {verite})"));
        }
    }

    let n = lignes.len().max(1);
    let total_pubs = lignes.iter().filter(|l| l.6 == "Pubs").count();
    println!("Exactitude          : {justes}/{n} ({:.1} %)", 100.0 * justes as f64 / n as f64);
    println!("Mails utiles en Pubs: {}   ← objectif 0", fausses_pubs.len());
    println!("Pubs manquées       : {pubs_manquees}/{total_pubs} (restent dans la boîte de réception)");
    println!("Avec exemples       : {avec_exemples}/{n} mails (Corrections passées du même expéditeur)");
    println!("Tranchés par mémoire: {} (dont {} justes)", par_memoire.0, par_memoire.1);
    println!("Vitesse             : {:.2} s/mail", debut.elapsed().as_secs_f64() / n as f64);
    for f in &fausses_pubs {
        println!("  ✗ {f}");
    }
    if !erreurs.is_empty() {
        println!("Erreurs (comptées comme fausses) : {}", erreurs.len());
        for e in erreurs.iter().take(5) {
            println!("  ! {}", e.chars().take(160).collect::<String>());
        }
    }
    if details {
        println!("\nGarde-fous déclenchés ({}) :", sauvees.len());
        for s in &sauvees {
            println!("  • {s}");
        }
        println!("\nConfusion (toi → IA) :");
        for (verite, _) in CATEGORIES.iter().map(|(_, c)| (c.to_string(), ())) {
            let ligne: Vec<String> = CATEGORIES
                .iter()
                .filter_map(|(_, ia)| confusion.get(&(verite.clone(), *ia)).map(|k| format!("{ia}={k}")))
                .collect();
            if !ligne.is_empty() {
                println!("  {verite:<14} → {}", ligne.join("  "));
            }
        }
    }
    Ok(())
}
