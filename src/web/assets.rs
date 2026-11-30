//! Feuille de style et script de l'interface, servis depuis le binaire (aucune dépendance externe).

use axum::http::header;
use axum::response::IntoResponse;

pub async fn css() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], CSS)
}

pub async fn js() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], JS)
}

const CSS: &str = r#"
:root{
  --fond:#f4f4f6; --panneau:#ffffff; --panneau-2:#fafafb; --survol:#f1f1f4; --selection:#ecebfd;
  --texte:#16161d; --texte-2:#4a4a57; --doux:#7b7b89; --bord:#e6e6eb; --bord-fort:#d6d6de;
  --accent:#5b54e8; --accent-fort:#4840d6; --accent-doux:#eeedfd; --accent-texte:#fff;
  --erreur:#c4321e; --erreur-doux:#fdecea; --succes:#16794a; --succes-doux:#e7f6ee;
  --c-important:#d9480f; --c-perso:#8b3fd9; --c-factures:#0c8577; --c-notif:#4b6584; --c-pubs:#b7791f; --c-aucune:#9a9aa8;
  --ombre:0 1px 2px rgba(16,16,30,.06),0 4px 16px rgba(16,16,30,.06);
  --rayon:12px; --rayon-petit:8px;
  --police:"Inter",ui-sans-serif,system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;
}
@media (prefers-color-scheme:dark){:root{
  --fond:#0f0f13; --panneau:#17171c; --panneau-2:#1b1b21; --survol:#202028; --selection:#25233f;
  --texte:#ececf1; --texte-2:#b9b9c6; --doux:#86869a; --bord:#26262e; --bord-fort:#33333d;
  --accent:#8b85ff; --accent-fort:#a19cff; --accent-doux:#24223d; --accent-texte:#0e0d24;
  --erreur:#ff7a66; --erreur-doux:#3a1d19; --succes:#4fd08b; --succes-doux:#163024;
  --c-important:#ff8a4c; --c-perso:#c08cff; --c-factures:#3fd4bf; --c-notif:#8fa8c8; --c-pubs:#f2c14e; --c-aucune:#7b7b8c;
  --ombre:0 1px 2px rgba(0,0,0,.4),0 8px 24px rgba(0,0,0,.35);
}}
*{box-sizing:border-box}
html,body{height:100%}
body{margin:0;background:var(--fond);color:var(--texte);font:14px/1.5 var(--police);-webkit-font-smoothing:antialiased;text-rendering:optimizeLegibility}
a{color:var(--accent);text-decoration:none}
button,input,select{font:inherit;color:inherit}
svg{width:18px;height:18px;flex:none}
kbd{font:11px/1 ui-monospace,SFMono-Regular,Menlo,monospace;padding:2px 5px;border:1px solid var(--bord-fort);border-bottom-width:2px;border-radius:5px;background:var(--panneau);color:var(--texte-2)}
.doux{color:var(--doux)}
:focus-visible{outline:2px solid var(--accent);outline-offset:2px;border-radius:6px}

/* ---------- Structure ---------- */
.app{display:grid;grid-template-columns:240px minmax(320px,400px) minmax(0,1fr);height:100vh;height:100dvh;overflow:hidden}
.barre-laterale{display:flex;flex-direction:column;gap:18px;padding:18px 12px 12px;overflow-y:auto;background:var(--fond)}
.col-liste{display:flex;flex-direction:column;min-height:0;background:var(--panneau);border-left:1px solid var(--bord);border-right:1px solid var(--bord)}
.col-lecture{display:flex;flex-direction:column;min-height:0;min-width:0;background:var(--panneau)}

/* ---------- Barre latérale ---------- */
.marque{display:flex;align-items:center;gap:10px;font-weight:700;font-size:16px;letter-spacing:-.01em;padding:0 8px}
.logo-carre{display:grid;place-items:center;width:28px;height:28px;border-radius:8px;background:linear-gradient(135deg,var(--accent),#9b5de5);color:#fff;font-size:14px;font-weight:800}
.nav{display:flex;flex-direction:column;gap:2px}
.nav-titre{font-size:11px;font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--doux);padding:4px 10px}
.nav-entree{display:flex;align-items:center;gap:10px;padding:7px 10px;border-radius:var(--rayon-petit);color:var(--texte-2);font-weight:500;transition:background .12s}
.nav-entree:hover{background:var(--survol);color:var(--texte)}
.nav-entree.actif{background:var(--panneau);color:var(--texte);box-shadow:var(--ombre)}
.nav-icone{display:grid;place-items:center;width:18px;color:var(--accent)}
.nav-libelle{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.nav-compte{font-size:12px;font-variant-numeric:tabular-nums;color:var(--doux)}
.nav-entree.actif .nav-compte{color:var(--texte-2)}
.nav-non-lus{font-weight:700;color:var(--texte)!important;background:var(--accent-doux);padding:0 7px;border-radius:999px;font-size:11.5px;line-height:18px}
.nav-sep{height:1px;background:var(--bord);margin:6px 10px}
.pastille{display:inline-block;width:8px;height:8px;border-radius:50%;background:currentColor;flex:none}
.nav-entree .pastille{margin:0 5px}
.synchro{margin-top:auto;display:flex;flex-direction:column;gap:6px;padding:0 2px}
.synchro form{margin:0}
.bouton-synchro{display:flex;align-items:center;justify-content:center;gap:8px;width:100%;padding:8px 12px;border:1px solid var(--bord-fort);border-radius:var(--rayon-petit);background:var(--panneau);color:var(--texte);font-weight:600;cursor:pointer;transition:border-color .12s,background .12s}
.bouton-synchro:hover:not(:disabled){border-color:var(--accent);color:var(--accent)}
.bouton-synchro:disabled{cursor:progress;color:var(--doux)}
.synchro-icone{display:flex}
.synchro[data-en-cours] .synchro-icone{animation:tourne 1s linear infinite}
@keyframes tourne{to{transform:rotate(360deg)}}
.synchro-allumer{display:block;width:100%;margin:6px 0 2px;font-size:12px;text-align:center}
.synchro-info{margin:0;font-size:11.5px;line-height:1.45;color:var(--doux);text-align:center}
.synchro-info .erreur{color:var(--erreur)}
.compte{display:flex;align-items:center;gap:10px;padding:10px;border-radius:var(--rayon);background:var(--panneau);border:1px solid var(--bord)}
.compte-infos{min-width:0}
.compte-nom{font-weight:600;display:block}
.compte-liens{display:flex;gap:10px;font-size:12px}
.compte-liens form{margin:0}
button.lien{background:none;border:0;padding:0;color:var(--accent);cursor:pointer}
.compte-liens a,.compte-liens button.lien{color:var(--doux)}
.compte-liens a:hover,.compte-liens button.lien:hover{color:var(--accent)}

/* ---------- Couleurs des Catégories ---------- */
.c-important{color:var(--c-important)}.c-perso{color:var(--c-perso)}.c-factures{color:var(--c-factures)}
.c-notif{color:var(--c-notif)}.c-pubs{color:var(--c-pubs)}.c-aucune{color:var(--c-aucune)}

/* ---------- Liste ---------- */
.liste-entete{display:flex;flex-direction:column;gap:10px;padding:16px 16px 12px;border-bottom:1px solid var(--bord)}
.liste-entete h1{font-size:18px;margin:0;letter-spacing:-.01em}
.liste-titre{display:flex;align-items:center;justify-content:space-between;gap:10px}
.filtre-lu{display:flex;padding:2px;border-radius:999px;background:var(--panneau-2);border:1px solid var(--bord)}
.filtre{padding:3px 10px;border-radius:999px;font-size:12.5px;font-weight:500;color:var(--doux)}
.filtre:hover{color:var(--texte)}
.filtre.actif{background:var(--panneau);color:var(--texte);box-shadow:var(--ombre)}
.recherche{position:relative}
.recherche-icone{position:absolute;left:10px;top:50%;transform:translateY(-50%);color:var(--doux);display:flex}
.recherche input{width:100%;padding:8px 12px 8px 36px;border:1px solid var(--bord);border-radius:var(--rayon-petit);background:var(--panneau-2);transition:border-color .12s,background .12s}
.recherche input:focus{outline:none;border-color:var(--accent);background:var(--panneau);box-shadow:0 0 0 3px var(--accent-doux)}
.bandeau{margin:0;padding:8px 16px;font-size:12.5px;color:var(--texte-2);background:var(--panneau-2);border-bottom:1px solid var(--bord)}
.liste{flex:1;overflow-y:auto;overscroll-behavior:contain}
.groupe{position:sticky;top:0;z-index:1;padding:10px 16px 6px;font-size:11.5px;font-weight:600;color:var(--doux);text-transform:uppercase;letter-spacing:.05em;background:color-mix(in srgb,var(--panneau) 92%,transparent);backdrop-filter:blur(6px)}
.ligne{position:relative;display:flex;gap:12px;padding:10px 16px 10px 20px;color:var(--texte);border-left:3px solid transparent;transition:background .1s}
/* Mails lus : plus discrets. Non lus : pastille, texte en gras, fond légèrement teinté. */
.ligne .ligne-de,.ligne .ligne-objet{color:var(--texte-2);font-weight:500}
.ligne .ligne-objet{font-weight:400}
.ligne.non-lu{background:color-mix(in srgb,var(--accent) 5%,var(--panneau))}
.ligne.non-lu .ligne-de{color:var(--texte);font-weight:700}
.ligne.non-lu .ligne-objet{color:var(--texte);font-weight:600}
.ligne.non-lu .ligne-date{color:var(--accent);font-weight:600}
.point-non-lu{position:absolute;left:7px;top:50%;width:8px;height:8px;margin-top:-4px;border-radius:50%;background:transparent}
.ligne.non-lu .point-non-lu{background:var(--accent)}
.ligne:hover{background:var(--survol)}
.ligne.selection{background:var(--selection);border-left-color:var(--accent)}
.avatar{display:grid;place-items:center;width:36px;height:36px;border-radius:50%;flex:none;font-size:13px;font-weight:700;letter-spacing:.02em;color:hsl(var(--h) 55% 32%);background:hsl(var(--h) 70% 90%)}
@media (prefers-color-scheme:dark){.avatar{color:hsl(var(--h) 70% 82%);background:hsl(var(--h) 35% 24%)}}
.ligne-corps{flex:1;min-width:0}
.ligne-haut{display:flex;align-items:baseline;gap:8px}
.ligne-de{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.ligne-date{font-size:12px;color:var(--doux);font-variant-numeric:tabular-nums;white-space:nowrap}
.ligne-objet{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--texte)}
.ligne-bas{display:flex;align-items:center;gap:8px;margin-top:1px}
.ligne-extrait{flex:1;min-width:0;font-size:13px;color:var(--doux);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.ligne-boite{font-size:11px;color:var(--doux);max-width:110px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.puce{display:inline-flex;align-items:center;gap:5px;font-size:11.5px;font-weight:600;padding:1px 8px;border-radius:999px;white-space:nowrap;background:color-mix(in srgb,currentColor 12%,transparent)}
.vide{padding:48px 24px;text-align:center;color:var(--doux)}
.pages{display:flex;justify-content:space-between;gap:8px;padding:12px 16px 20px}
.bouton{display:inline-flex;align-items:center;gap:6px;padding:7px 12px;border:1px solid var(--bord);border-radius:var(--rayon-petit);background:var(--panneau);color:var(--texte-2);font-weight:500}
.bouton:hover{border-color:var(--bord-fort);color:var(--texte)}

/* ---------- Lecture ---------- */
.lecture-vide{display:grid;place-items:center;text-align:center;color:var(--doux);background:var(--panneau-2)}
.vide-icone{display:grid;place-items:center;width:56px;height:56px;margin:0 auto 12px;border-radius:16px;background:var(--panneau);border:1px solid var(--bord);color:var(--accent)}
.vide-icone svg{width:26px;height:26px}
.raccourcis{font-size:12.5px;line-height:2}
.lecture-barre{display:none;align-items:center;gap:8px;padding:8px 10px;border-bottom:1px solid var(--bord)}
.lecture-barre-titre{flex:1;min-width:0;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.bouton-icone{display:grid;place-items:center;width:36px;height:36px;border-radius:10px;color:var(--texte-2)}
.bouton-icone:hover{background:var(--survol);color:var(--texte)}
.lecture-defile{flex:1;min-height:0;overflow-y:auto;display:flex;flex-direction:column;padding:24px 28px 28px;gap:16px}
.lecture-titre{display:flex;align-items:flex-start;justify-content:space-between;gap:12px}
.lecture-titre .marquer-non-lu{flex:none;margin-top:2px}
.marquer-non-lu{margin:0}
.bouton-texte{display:inline-flex;align-items:center;gap:6px;padding:5px 10px;border:1px solid var(--bord);border-radius:999px;background:var(--panneau);color:var(--texte-2);font-size:12.5px;font-weight:500;cursor:pointer;white-space:nowrap}
.bouton-texte:hover{border-color:var(--accent);color:var(--accent)}
.pastille-non-lu{width:7px;height:7px;border-radius:50%;background:var(--accent)}
.lecture-entete h2{margin:0 0 14px;font-size:21px;line-height:1.3;letter-spacing:-.015em;overflow-wrap:anywhere}
.expediteur{display:flex;align-items:center;gap:12px}
.expediteur .avatar{width:40px;height:40px;font-size:14px}
.exp-nom{font-weight:600;overflow-wrap:anywhere}
.exp-adresse{font-weight:400;color:var(--doux);margin-left:6px;font-size:13px}
.exp-meta{font-size:12.5px;color:var(--doux)}
.classement{display:flex;flex-direction:column;gap:10px;padding:12px;border:1px solid var(--bord);border-radius:var(--rayon);background:var(--panneau-2)}
.classement form{margin:0}
.classement-info{display:flex;align-items:center;gap:10px;font-size:13px}
.segments{display:flex;flex-wrap:wrap;gap:6px}
.segment{display:inline-flex;align-items:center;gap:7px;padding:6px 11px;border-radius:999px;border:1px solid var(--bord);background:var(--panneau);font-size:13px;font-weight:500;cursor:pointer;transition:border-color .12s,background .12s;color:var(--texte-2)}
.segment .pastille{width:7px;height:7px}
.segment:hover{border-color:currentColor}
.segment.actif{border-color:currentColor;background:color-mix(in srgb,currentColor 12%,var(--panneau));font-weight:600}
.segment.c-important.actif{color:var(--c-important)}
.segment:not(.actif){color:var(--texte-2)}
.segment:not(.actif).c-important .pastille{color:var(--c-important)}.segment:not(.actif).c-perso .pastille{color:var(--c-perso)}
.segment:not(.actif).c-factures .pastille{color:var(--c-factures)}.segment:not(.actif).c-notif .pastille{color:var(--c-notif)}
.segment:not(.actif).c-pubs .pastille{color:var(--c-pubs)}
.pas-pub{display:flex;align-items:center;gap:12px;flex-wrap:wrap;padding-top:10px;border-top:1px dashed var(--bord-fort)}
.pas-pub .doux{font-size:12.5px;flex:1;min-width:200px}
button.principal,a.principal{display:inline-flex;justify-content:center;align-items:center;gap:6px;padding:8px 14px;border:0;border-radius:var(--rayon-petit);background:var(--accent);color:var(--accent-texte);font-weight:600;cursor:pointer;transition:background .12s,transform .05s}
button.principal:hover,a.principal:hover{background:var(--accent-fort)}
button.principal:active{transform:translateY(1px)}
button.large{width:100%;padding:10px 14px}
.outils-corps{display:flex;align-items:center;gap:14px;flex-wrap:wrap;font-size:12.5px}
.outils-corps .doux{flex:1;min-width:200px}
.lien-outil{font-weight:600}
.corps-texte{white-space:pre-wrap;overflow-wrap:anywhere;font-size:14.5px;line-height:1.65;max-width:72ch}
.corps-html{flex:1;width:100%;min-height:65vh;border:1px solid var(--bord);border-radius:var(--rayon);background:#fff}

/* ---------- Pages de connexion ---------- */
.page-carte{min-height:100vh;min-height:100dvh;display:grid;place-items:center;padding:24px 16px}
.carte{width:100%;max-width:380px;background:var(--panneau);border:1px solid var(--bord);border-radius:16px;box-shadow:var(--ombre);padding:28px}
.marque-centre{justify-content:center;margin-bottom:18px;padding:0}
.carte h1{font-size:20px;margin:0 0 6px;text-align:center;letter-spacing:-.01em}
.carte > p.doux{text-align:center;margin:0 0 6px}
.pile{display:flex;flex-direction:column;gap:14px;margin-top:18px}
.pile label{display:flex;flex-direction:column;gap:6px;font-weight:500;font-size:13px}
.pile label small{font-weight:400;margin-top:-4px}
.pile input{padding:10px 12px;border:1px solid var(--bord-fort);border-radius:var(--rayon-petit);background:var(--panneau);transition:border-color .12s,box-shadow .12s}
.pile input:focus{outline:none;border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-doux)}
.message{margin:14px 0 0;padding:10px 12px;border-radius:var(--rayon-petit);font-size:13px}
.message.erreur{background:var(--erreur-doux);color:var(--erreur)}
.message.succes{background:var(--succes-doux);color:var(--succes)}
.retour-carte{display:inline-flex;align-items:center;gap:4px;font-size:13px;margin-bottom:8px}

/* ---------- Boîtes mail ---------- */
.page-large{max-width:720px;margin:0 auto;padding:28px 16px 48px}
.page-large h1{font-size:24px;letter-spacing:-.015em;margin:4px 0 18px}
.panneau{background:var(--panneau);border:1px solid var(--bord);border-radius:var(--rayon);padding:18px 20px;margin-bottom:18px}
.panneau h2{font-size:16px;margin:0 0 8px}
.google-agenda{display:flex;flex-wrap:wrap;align-items:center;gap:8px 16px}
.google-agenda h2{width:100%;margin:0}
.google-agenda p.doux{flex:1 1 280px;margin:0}
.page-retour{max-width:480px;margin:15vh auto;padding:0 16px;text-align:center}
.panneau > p.doux{margin:0 0 4px;font-size:13px}
.boites{list-style:none;margin:8px 0 0;padding:0}
.boite-ligne{display:flex;align-items:center;gap:12px;padding:12px 0}
.boite-ligne + .boite-ligne{border-top:1px solid var(--bord)}
.boite-infos{flex:1;min-width:0;font-size:13px}
.boite-adresse{display:flex;align-items:center;gap:8px;font-weight:600;font-size:14px;overflow-wrap:anywhere}
.erreur{color:var(--erreur)}
.choix-fournisseur{display:flex;gap:8px;border:0;padding:0;margin:0;flex-wrap:wrap}
.choix-fournisseur legend{font-weight:500;font-size:13px;margin-bottom:6px;padding:0}
.choix-fournisseur label{flex-direction:row!important;align-items:center;gap:8px!important;padding:8px 14px;border:1px solid var(--bord-fort);border-radius:999px;cursor:pointer}
.choix-fournisseur label:has(input:checked){border-color:var(--accent);background:var(--accent-doux);color:var(--texte)}
.choix-fournisseur input{accent-color:var(--accent);margin:0}
.aide-gmail{font-size:13px;background:var(--panneau-2);border:1px solid var(--bord);border-radius:var(--rayon-petit);padding:10px 14px}
.aide-gmail ol{margin:6px 0 0;padding-left:20px;color:var(--texte-2)}
.aide-gmail li+li{margin-top:2px}
.champs-imap{display:none;flex-direction:column;gap:14px}
.ajout:has(input[value=imap]:checked) .champs-imap{display:flex}
.ajout:has(input[value=imap]:checked) .aide-gmail,.ajout:has(input[value=imap]:checked) .indice-gmail{display:none}
.bouton.large{justify-content:center;width:100%;padding:10px 14px}
button.danger{background:var(--erreur)}
button.danger:hover{background:var(--erreur);filter:brightness(1.1)}

/* ---------- Organisation : Bloc-notes et Rendez-vous ---------- */
.app-outil{grid-template-columns:240px minmax(0,1fr)}
.col-outil{min-height:0;overflow-y:auto;background:var(--panneau);border-left:1px solid var(--bord)}
.outil{max-width:760px;margin:0 auto;padding:28px 24px 48px}
.outil-entete h1{font-size:22px;margin:0 0 4px;letter-spacing:-.015em}
.outil-entete p{margin:0 0 18px;font-size:13px}
.centre{text-align:center}
.ajout-tache{display:flex;gap:8px;margin-bottom:16px;flex-wrap:wrap}
.ajout-tache input{padding:9px 12px;border:1px solid var(--bord-fort);border-radius:var(--rayon-petit);background:var(--panneau)}
.ajout-tache input[name=titre]{flex:1 1 240px}
.ajout-tache input:focus{outline:none;border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-doux)}
.taches{list-style:none;margin:0;padding:0;border:1px solid var(--bord);border-radius:var(--rayon);overflow:hidden}
.tache{display:flex;align-items:center;gap:12px;padding:10px 14px;background:var(--panneau)}
.tache + .tache{border-top:1px solid var(--bord)}
.tache form{margin:0}
.case{width:20px;height:20px;border-radius:6px;border:2px solid var(--bord-fort);background:var(--panneau);cursor:pointer;padding:0;display:grid;place-items:center}
.case:hover{border-color:var(--accent)}
.tache.faite .case{background:var(--accent);border-color:var(--accent)}
.tache.faite .case::after{content:"";width:5px;height:10px;border:solid var(--accent-texte);border-width:0 2px 2px 0;transform:rotate(45deg) translate(-1px,-1px)}
.tache-corps{flex:1;min-width:0}
.tache-titre{font-weight:500;overflow-wrap:anywhere}
.tache.faite .tache-titre{text-decoration:line-through;color:var(--doux)}
.tache-meta{display:flex;gap:10px;flex-wrap:wrap;font-size:12.5px;margin-top:1px}
.tache-meta a{color:var(--doux);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:380px}
.tache-meta a:hover{color:var(--accent)}
.echeance{color:var(--texte-2);font-weight:500}
.echeance.proche{color:var(--c-important)}
.echeance.retard{color:var(--erreur)}
.supprimer{font-size:20px;line-height:1;opacity:.5}
.tache:hover .supprimer{opacity:1}
.rdvs{list-style:none;margin:6px 0 0;padding:0}
.rdv{display:flex;align-items:center;gap:14px;padding:12px 0}
.rdv + .rdv{border-top:1px solid var(--bord)}
.rdv-date{display:flex;flex-direction:column;align-items:center;justify-content:center;width:52px;height:56px;flex:none;border-radius:12px;background:var(--accent-doux);color:var(--accent)}
.rdv-jour{font-size:20px;font-weight:700;line-height:1}
.rdv-mois{font-size:11.5px;font-weight:600;text-transform:uppercase;letter-spacing:.04em}
.rdv-corps{flex:1;min-width:0;font-size:13px}
.rdv-titre{font-weight:600;font-size:14.5px;overflow-wrap:anywhere}
.rdv-source{display:inline-block;margin-top:2px;color:var(--doux);max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.rdv-source:hover{color:var(--accent)}
.rdv-provenance{display:flex;gap:8px;align-items:center;flex-wrap:wrap;min-width:0}
.provenance-domaine{opacity:.85}
.nouvel-expediteur{color:var(--erreur);cursor:help}
.rdv-actions{display:flex;gap:8px;align-items:center;flex-wrap:wrap}
.rdv-actions form{margin:0}
button.principal:disabled{opacity:.5;cursor:not-allowed}
.boite-ligne form{margin:0}
@media (max-width:820px){
  .app-outil{display:flex;flex-direction:column}
  .col-outil{flex:1;border:0}
  .outil{padding:18px 16px 40px}
  .rdv{flex-wrap:wrap}
  .rdv-actions{width:100%;padding-left:66px}
}

/* ---------- Retours visuels ---------- */
.toast{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:10;padding:10px 16px;border-radius:999px;background:var(--texte);color:var(--panneau);font-size:13px;box-shadow:var(--ombre);animation:toast 2.8s ease forwards;pointer-events:none}
@keyframes toast{0%{opacity:0;transform:translate(-50%,8px)}8%,80%{opacity:1;transform:translate(-50%,0)}100%{opacity:0;transform:translate(-50%,4px)}}
body::before{content:"";position:fixed;top:0;left:0;height:2px;width:0;background:var(--accent);z-index:20;transition:width .3s ease,opacity .2s}
body.chargement::before{width:70%;transition:width 1.2s cubic-bezier(.2,.7,.3,1)}

/* ---------- Écrans moyens ---------- */
@media (max-width:1180px){
  .app{grid-template-columns:200px minmax(300px,360px) minmax(0,1fr)}
  .lecture-defile{padding:20px}
}

/* ---------- Téléphone : une colonne à la fois ---------- */
@media (max-width:820px){
  .app{display:flex;flex-direction:column}
  .barre-laterale{flex-direction:row;align-items:center;gap:10px;padding:10px 12px;overflow-x:auto;overflow-y:hidden;border-bottom:1px solid var(--bord);scrollbar-width:none}
  .barre-laterale::-webkit-scrollbar{display:none}
  .marque span:last-child{display:none}
  .nav{flex-direction:row;gap:6px}
  .nav-titre,.nav-sep{display:none}
  .nav-entree{white-space:nowrap;padding:6px 12px;border-radius:999px;border:1px solid var(--bord);background:var(--panneau)}
  .nav-entree.actif{background:var(--accent);border-color:var(--accent);color:var(--accent-texte);box-shadow:none}
  .nav-entree.actif .nav-compte,.nav-entree.actif .nav-icone{color:var(--accent-texte)}
  .nav-libelle{overflow:visible}
  .nav-boites{display:none}
  .synchro{margin:0;flex:none}
  .synchro-info,.synchro-allumer{display:none}
  .bouton-synchro{width:auto;padding:6px 10px;border-radius:999px;white-space:nowrap}
  .compte{margin:0;padding:0;border:0;background:none}
  .compte .avatar{display:none}
  .compte-nom{display:none}
  .compte-liens{white-space:nowrap}
  .col-liste{flex:1;border:0}
  .col-lecture{flex:1}
  .app:not(.ouvert) .col-lecture{display:none}
  .app.ouvert .barre-laterale,.app.ouvert .col-liste{display:none}
  .lecture-barre{display:flex}
  .lecture-entete h2,.lecture-titre .marquer-non-lu{display:none}
  .lecture-defile{padding:16px}
  .lecture-vide{display:none}
  .corps-html{min-height:70vh}
}
@media (prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important}}
"#;

const JS: &str = r#"
// Navigation sans rechargement : on récupère la page rendue par le serveur et on remplace #app.
// Sans JavaScript, tout fonctionne quand même avec des liens et des formulaires classiques.
(() => {
  const nettoyerUrl = (u) => { const x = new URL(u, location.href); x.searchParams.delete('ok'); return x.pathname + x.search; };

  async function aller(url, options = {}, empiler = true) {
    const liste = document.querySelector('.liste');
    const cle = liste && liste.dataset.cle, defil = liste ? liste.scrollTop : 0;
    document.body.classList.add('chargement');
    let r;
    try { r = await fetch(url, options); } catch (e) { location.href = url; return; }
    const finale = new URL(r.url);
    const html = await r.text();
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const neuf = doc.getElementById('app');
    if (!neuf || finale.pathname === '/connexion') { location.href = r.url; return; }
    document.getElementById('app').replaceWith(neuf);
    document.title = doc.title;
    const l2 = document.querySelector('.liste');
    if (l2 && l2.dataset.cle === cle) l2.scrollTop = defil;
    if (empiler) history.pushState({}, '', nettoyerUrl(r.url));
    else history.replaceState({}, '', nettoyerUrl(r.url));
    document.querySelector('.ligne.selection')?.scrollIntoView({ block: 'nearest' });
    document.body.classList.remove('chargement');
    surveillerSynchro();
  }

  // Pendant une Synchro, on demande son état toutes les 3 s puis on réaffiche la page à la fin.
  let surveillance = null;
  function surveillerSynchro() {
    if (surveillance || !document.querySelector('.synchro[data-en-cours]')) return;
    surveillance = setInterval(async () => {
      try {
        const r = await fetch('/synchro', { cache: 'no-store' });
        const e = await r.json();
        if (!e.en_cours) {
          clearInterval(surveillance);
          surveillance = null;
          aller(location.href, {}, false);
        }
      } catch (_) {}
    }, 3000);
  }
  surveillerSynchro();

  document.addEventListener('click', (e) => {
    const a = e.target.closest('a[href]');
    if (!a || a.target || a.hasAttribute('data-plein') || e.defaultPrevented) return;
    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const u = new URL(a.href);
    if (u.origin !== location.origin || !document.getElementById('app')) return;
    e.preventDefault();
    aller(u.href);
  });

  // Formulaires à confirmer (ex. allumer le PC de Théo) : rien n'est envoyé sans accord.
  document.addEventListener('submit', (e) => {
    const f = e.target, msg = f.getAttribute('data-confirmer');
    if (msg && !confirm(msg)) { e.preventDefault(); e.stopImmediatePropagation(); }
  }, true);

  document.addEventListener('submit', (e) => {
    const f = e.target;
    if (f.hasAttribute('data-plein') || !document.getElementById('app')) return;
    e.preventDefault();
    const donnees = new FormData(f);
    if (e.submitter && e.submitter.name) donnees.set(e.submitter.name, e.submitter.value);
    const corps = new URLSearchParams(donnees);
    if ((f.getAttribute('method') || 'get').toLowerCase() === 'post') {
      aller(f.action, { method: 'POST', body: corps });
    } else {
      const u = new URL(f.action);
      for (const [k, v] of [...corps]) if (v === '') corps.delete(k);
      u.search = corps.toString();
      aller(u.href);
    }
  });

  window.addEventListener('popstate', () => aller(location.href, {}, false));

  // Recherche au fil de la frappe (après une courte pause).
  let minuteur;
  document.addEventListener('input', (e) => {
    if (!e.target.matches('.recherche input[type=search]')) return;
    clearTimeout(minuteur);
    const f = e.target.form;
    minuteur = setTimeout(() => f.requestSubmit(), 350);
  });

  // Raccourcis clavier.
  document.addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const dansChamp = e.target.closest('input, textarea, select');
    if (e.key === 'Escape') {
      if (dansChamp) { e.target.blur(); return; }
      const fermer = document.querySelector('.app.ouvert .fermer');
      if (fermer) { e.preventDefault(); fermer.click(); }
      return;
    }
    if (dansChamp) return;
    if (e.key === '/') { e.preventDefault(); document.querySelector('.recherche input')?.focus(); return; }
    if (e.key === 'j' || e.key === 'k') {
      const lignes = [...document.querySelectorAll('.ligne')];
      if (!lignes.length) return;
      const i = lignes.findIndex((l) => l.classList.contains('selection'));
      const cible = e.key === 'j' ? lignes[Math.min(i + 1, lignes.length - 1)] : lignes[Math.max(i - 1, 0)];
      if (cible && cible !== lignes[i]) { e.preventDefault(); cible.click(); }
      return;
    }
    if (e.key >= '1' && e.key <= '5') {
      const b = document.querySelectorAll('.segments .segment')[+e.key - 1];
      if (b && !b.classList.contains('actif')) { e.preventDefault(); b.click(); }
      return;
    }
    if (e.key === 'u') {
      const b = document.querySelector('.app.ouvert .marquer-non-lu button');
      if (b) { e.preventDefault(); b.click(); }
      return;
    }
    if (e.key === 'p') {
      const b = document.querySelector('.pas-pub button');
      if (b) { e.preventDefault(); b.click(); }
    }
  });

  // Retire ?ok=… de l'adresse : recharger la page ne doit pas réafficher la confirmation.
  if (new URL(location.href).searchParams.has('ok')) history.replaceState({}, '', nettoyerUrl(location.href));
})();
"#;
