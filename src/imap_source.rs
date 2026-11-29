//! Lecture d'une Boîte mail par IMAP, strictement en lecture seule :
//! EXAMINE (jamais SELECT) + BODY.PEEK => aucun drapeau modifié, rien n'est marqué lu.

use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use async_imap::{Client, Session, types::NameAttribute};
use futures::TryStreamExt;
use tokio::net::TcpStream;
use tokio_rustls::{TlsConnector, client::TlsStream, rustls};

pub struct ImapConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

pub struct RawMail {
    pub uid: u32,
    pub raw: Vec<u8>,
    /// Drapeau \Seen chez le fournisseur (seulement pour les mails complets).
    pub lu: bool,
}

type ImapSession = Session<TlsStream<TcpStream>>;

/// Le serveur a refusé l'identifiant ou le mot de passe. À ne pas retenter en boucle :
/// certains serveurs bloquent l'adresse IP après quelques échecs.
#[derive(Debug, thiserror::Error)]
#[error("identifiant ou mot de passe refusé par le serveur ({0})")]
pub struct IdentifiantsRefuses(pub String);

pub fn est_refus_identifiants(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.is::<IdentifiantsRefuses>())
}

/// Un dossier IMAP ouvert en lecture seule.
pub struct Dossier {
    session: ImapSession,
    pub uid_validity: u32,
}

async fn connect(cfg: &ImapConfig) -> Result<ImapSession> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls_cfg = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(tls_cfg));

    let tcp = TcpStream::connect((cfg.host.as_str(), cfg.port))
        .await
        .with_context(|| format!("connexion TCP à {}:{}", cfg.host, cfg.port))?;
    let server_name = rustls::pki_types::ServerName::try_from(cfg.host.clone())?;
    let tls = connector.connect(server_name, tcp).await.context("poignée de main TLS")?;

    let mut client = Client::new(tls);
    client
        .read_response()
        .await?
        .ok_or_else(|| anyhow!("pas de message d'accueil du serveur IMAP"))?;

    client
        .login(&cfg.user, &cfg.password)
        .await
        .map_err(|(e, _)| match e {
            // Réponse NO/BAD au LOGIN : le serveur a lu et refusé les identifiants.
            async_imap::error::Error::No(m) | async_imap::error::Error::Bad(m) => {
                anyhow::Error::new(IdentifiantsRefuses(m))
            }
            e => anyhow!("échec de connexion IMAP : {e}"),
        })
}

/// Nom du dossier des mails envoyés, repéré par son attribut \Sent (RFC 6154) :
/// son nom varie selon la langue (« [Gmail]/Messages envoyés », « Sent Items »…).
pub async fn dossier_envoyes(cfg: &ImapConfig) -> Result<Option<String>> {
    let mut session = connect(cfg).await?;
    let noms: Vec<_> = session.list(Some(""), Some("*")).await?.try_collect().await?;
    let envoyes = noms
        .iter()
        .find(|n| n.attributes().iter().any(|a| matches!(a, NameAttribute::Sent)))
        .map(|n| n.name().to_string());
    session.logout().await.ok();
    Ok(envoyes)
}

impl Dossier {
    pub async fn open(cfg: &ImapConfig, nom: &str) -> Result<Self> {
        let mut session = connect(cfg).await?;
        let mailbox = session.examine(nom).await.with_context(|| format!("EXAMINE {nom}"))?;
        let uid_validity = mailbox
            .uid_validity
            .ok_or_else(|| anyhow!("le serveur n'a pas donné d'UIDVALIDITY"))?;
        Ok(Self { session, uid_validity })
    }

    /// UIDs strictement supérieurs à `after`, triés du plus récent au plus ancien.
    pub async fn uids_after(&mut self, after: u32) -> Result<Vec<u32>> {
        // `UID n:*` renvoie toujours au moins le dernier mail, même s'il est < n : on refiltre.
        let mut uids: Vec<u32> = self
            .session
            .uid_search(format!("UID {}:*", after.saturating_add(1)))
            .await
            .context("UID SEARCH")?
            .into_iter()
            .filter(|&u| u > after)
            .collect();
        uids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(uids)
    }

    /// Mails complets.
    pub async fn fetch(&mut self, uids: &[u32]) -> Result<Vec<RawMail>> {
        self.fetch_query(uids, "(BODY.PEEK[] FLAGS)", false).await
    }

    /// En-têtes seulement (bien plus léger, suffit pour lire les destinataires).
    pub async fn fetch_headers(&mut self, uids: &[u32]) -> Result<Vec<RawMail>> {
        self.fetch_query(uids, "BODY.PEEK[HEADER]", true).await
    }

    async fn fetch_query(&mut self, uids: &[u32], query: &str, headers: bool) -> Result<Vec<RawMail>> {
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let set = uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let fetches: Vec<_> = self
            .session
            .uid_fetch(set, query)
            .await
            .context("UID FETCH")?
            .try_collect()
            .await?;
        Ok(fetches
            .iter()
            .filter_map(|f| {
                let data = if headers { f.header()? } else { f.body()? };
                let lu = f.flags().any(|fl| matches!(fl, async_imap::types::Flag::Seen));
                Some(RawMail { uid: f.uid?, raw: data.to_vec(), lu })
            })
            .collect())
    }

    /// UIDs des mails déjà lus chez le fournisseur (une seule commande, quelle que soit la taille).
    pub async fn uids_lus(&mut self) -> Result<Vec<u32>> {
        Ok(self.session.uid_search("SEEN").await.context("UID SEARCH SEEN")?.into_iter().collect())
    }

    pub async fn close(mut self) {
        self.session.logout().await.ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_un_refus_meme_enrobe() {
        let e = anyhow::Error::new(IdentifiantsRefuses("[AUTHENTICATIONFAILED]".into())).context("synchro de x");
        assert!(est_refus_identifiants(&e));
        assert!(!est_refus_identifiants(&anyhow!("connexion TCP impossible")));
    }
}
