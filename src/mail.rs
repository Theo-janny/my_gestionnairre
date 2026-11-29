//! Extraction des champs utiles d'un mail brut, et indices d'envoi de masse lus dans les en-têtes.

use chrono::{DateTime, Utc};
use mail_parser::MessageParser;

pub struct Mail {
    pub message_id: Option<String>,
    pub from_name: Option<String>,
    pub from_address: Option<String>,
    pub subject: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub body: String,
    pub html: Option<String>,
    pub signals: HeaderSignals,
    /// Mail envoyé par l'appli elle-même (invitation d'agenda) : à ne pas afficher.
    pub de_l_appli: bool,
}

/// Indices de mail de masse lus dans les en-têtes. Ce ne sont que des indices :
/// une facture ou une notification peut aussi avoir un lien de désinscription.
#[derive(Default)]
pub struct HeaderSignals {
    pub list_unsubscribe: bool,
    pub bulk_precedence: bool,
    pub list_id: bool,
}

impl HeaderSignals {
    pub fn is_bulk(&self) -> bool {
        self.list_unsubscribe || self.bulk_precedence || self.list_id
    }
}

impl Mail {
    pub fn from_display(&self) -> String {
        match (&self.from_name, &self.from_address) {
            (Some(n), Some(e)) => format!("{n} <{e}>"),
            (None, Some(e)) => e.clone(),
            (Some(n), None) => n.clone(),
            _ => String::new(),
        }
    }
}

pub fn parse(raw: &[u8]) -> Option<Mail> {
    let msg = MessageParser::default().parse(raw)?;

    let sender = msg.from().and_then(|a| a.first());

    let headers = msg.headers();
    let header = |name: &str| {
        headers
            .get(name)
            .map(|h| String::from_utf8_lossy(h.raw_value()).trim().to_ascii_lowercase())
    };
    let signals = HeaderSignals {
        list_unsubscribe: header("List-Unsubscribe").is_some(),
        bulk_precedence: header("Precedence").is_some_and(|p| p == "bulk" || p == "list" || p == "junk"),
        list_id: header("List-Id").is_some(),
    };

    let body = msg.body_text(0).map(|t| nettoyer(&t)).unwrap_or_default();
    // Un mail texte seul n'a pas de vraie partie HTML : mail-parser en fabrique une, on l'ignore.
    let html = msg
        .html_body()
        .next()
        .filter(|p| p.is_content_type("text", "html"))
        .and_then(|_| msg.body_html(0))
        .map(|h| h.replace('\0', ""));

    Some(Mail {
        message_id: msg.message_id().map(str::to_string),
        from_name: sender.as_ref().and_then(|s| s.name()).map(str::to_string),
        from_address: sender.as_ref().and_then(|s| s.address()).map(str::to_string),
        subject: msg.subject().unwrap_or("(sans objet)").to_string(),
        sent_at: msg
            .date()
            .and_then(|d| DateTime::parse_from_rfc3339(&d.to_rfc3339()).ok())
            .map(|d| d.with_timezone(&Utc)),
        body,
        html,
        de_l_appli: headers.get(crate::agenda::ENTETE_APPLI).is_some(),
        signals,
    })
}

/// Garde les retours à la ligne (lisibilité), mais réduit les espaces multiples
/// et pas plus d'une ligne vide d'affilée (les mails HTML convertis en sont pleins).
fn nettoyer(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    let mut lignes_vides = 0;
    for ligne in texte.lines() {
        let ligne = ligne.split_whitespace().collect::<Vec<_>>().join(" ");
        if ligne.is_empty() {
            lignes_vides += 1;
            if lignes_vides > 1 {
                continue;
            }
        } else {
            lignes_vides = 0;
        }
        sortie.push_str(&ligne);
        sortie.push('\n');
    }
    sortie.trim().to_string()
}

/// Adresses (en minuscules) des destinataires d'un mail envoyé : To, Cc et Bcc.
pub fn destinataires(raw_headers: &[u8]) -> Vec<String> {
    let Some(msg) = MessageParser::default().parse(raw_headers) else {
        return Vec::new();
    };
    let headers = msg.headers();
    let mut adresses: Vec<String> = [headers.to(), headers.cc(), headers.bcc()]
        .into_iter()
        .flatten()
        .flat_map(|liste| liste.mailboxes().filter_map(|m| m.address().map(str::to_lowercase)).collect::<Vec<_>>())
        .collect();
    adresses.sort_unstable();
    adresses.dedup();
    adresses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garde_les_paragraphes() {
        assert_eq!(nettoyer("Bonjour,  \r\n\r\n\r\n\r\n   Ça   va ?\nÀ+"), "Bonjour,\n\nÇa va ?\nÀ+");
    }

    #[test]
    fn lit_les_destinataires_d_un_mail_envoye() {
        let h = b"From: moi@gmail.com\r\nTo: Marie <Marie.D@Example.com>, paul@example.com\r\nCc: marie.d@example.com\r\nBcc: secret@example.com\r\nSubject: x\r\n\r\n";
        assert_eq!(
            destinataires(h),
            vec!["marie.d@example.com", "paul@example.com", "secret@example.com"]
        );
    }

    const NEWSLETTER: &[u8] = b"From: Shop <news@shop.example>\r\nTo: a@b.c\r\nSubject: Soldes\r\nDate: Sat, 21 Nov 2026 10:00:00 +0100\r\nList-Unsubscribe: <mailto:unsub@shop.example>\r\nList-Id: Shop news <news.shop.example>\r\nPrecedence: bulk\r\n\r\nPromo -50%\r\n";
    const PERSO: &[u8] = b"From: Marie <marie@example.com>\r\nTo: a@b.c\r\nSubject: Ce soir ?\r\n\r\nOn mange ensemble ?\r\n";

    #[test]
    fn detecte_les_signaux_de_masse() {
        let m = parse(NEWSLETTER).unwrap();
        assert!(m.signals.list_unsubscribe, "List-Unsubscribe");
        assert!(m.signals.list_id, "List-Id");
        assert!(m.signals.bulk_precedence, "Precedence");
        assert_eq!(m.sent_at.unwrap().to_rfc3339(), "2026-11-21T09:00:00+00:00");
    }

    #[test]
    fn mail_perso_sans_signal() {
        let m = parse(PERSO).unwrap();
        assert!(!m.signals.is_bulk());
        assert_eq!(m.from_display(), "Marie <marie@example.com>");
        assert!(m.sent_at.is_none());
        assert!(m.html.is_none(), "un mail texte seul n'a pas de HTML");
    }

    #[test]
    fn garde_la_partie_html() {
        let raw = b"From: a@b.c\r\nSubject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=XX\r\n\r\n--XX\r\nContent-Type: text/plain\r\n\r\nBonjour\r\n--XX\r\nContent-Type: text/html\r\n\r\n<p>Bonjour <b>toi</b></p>\r\n--XX--\r\n";
        let m = parse(raw).unwrap();
        assert_eq!(m.body, "Bonjour");
        assert!(m.html.unwrap().contains("<b>toi</b>"));
    }
}
