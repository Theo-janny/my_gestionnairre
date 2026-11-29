//! Règles qui empêchent un mail d'être classé en Pubs, quoi qu'en dise le modèle.
//! Une Pub manquée coûte peu (elle reste dans la boîte de réception) ; un mail utile rangé
//! dans les Pubs coûte cher. Les règles penchent donc volontairement du côté prudent.

use crate::mail::Mail;

/// Débuts de mots de l'objet qui signalent un mail lié à un compte, un achat ou un code.
const PREFIXES_OBJET: &[&str] = &[
    "billet", "ticket", "code", "vérif", "verif", "password", "commande", "order", "facture",
    "invoice", "reçu", "receipt", "livraison", "delivery", "colis", "compte", "account", "sécurité",
    "security", "connexion", "login", "réservation", "booking", "abonnement", "subscription",
    "paiement", "payment",
];

/// Expressions cherchées dans l'objet et dans le corps.
const EXPRESSIONS: &[&str] = &["mot de passe", "sign-in", "sign in", "code de vérification", "verification code"];

/// Renvoie la raison pour laquelle ce mail ne peut pas être une Pub, s'il y en a une.
pub fn jamais_pub(mail: &Mail) -> Option<&'static str> {
    let objet = mail.subject.to_lowercase();
    let mots = objet.split(|c: char| !c.is_alphanumeric() && c != '-');
    for mot in mots {
        if let Some(p) = PREFIXES_OBJET.iter().find(|p| mot.starts_with(**p)) {
            return Some(p);
        }
    }
    let corps = mail.body.to_lowercase();
    EXPRESSIONS
        .iter()
        .find(|e| objet.contains(**e) || corps.contains(**e))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::HeaderSignals;

    fn mail(objet: &str, corps: &str) -> Mail {
        Mail {
            message_id: None,
            from_name: None,
            from_address: None,
            subject: objet.into(),
            sent_at: None,
            body: corps.into(),
            html: None,
            de_l_appli: false,
            signals: HeaderSignals::default(),
        }
    }

    #[test]
    fn bloque_les_mails_lies_a_un_achat_ou_un_compte() {
        assert!(jamais_pub(&mail("[IMAGINE DRAGONS] - Vos billets mobiles sont disponibles", "")).is_some());
        assert!(jamais_pub(&mail("Please register your password", "")).is_some());
        assert!(jamais_pub(&mail("Bonjour", "Voici votre code de vérification : 1234")).is_some());
    }

    #[test]
    fn laisse_passer_les_pubs_ordinaires() {
        assert!(jamais_pub(&mail("💥 Nouvelles offres Black Friday 💥", "Profitez de -50 %")).is_none());
        assert!(jamais_pub(&mail("Profitez des offres VIP de janvier", "")).is_none());
        // « bordure » ne doit pas déclencher « order » : on compare des débuts de mots.
        assert!(jamais_pub(&mail("Nouvelle bordure de jardin", "")).is_none());
    }
}
