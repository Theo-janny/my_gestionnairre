//! Chiffrement des identifiants des Boîtes mail (AES-256-GCM).
//! La clé vient de la variable CLE_CHIFFREMENT (64 caractères hexadécimaux) : sans elle, les
//! mots de passe stockés en base sont illisibles. La perdre oblige à ressaisir les mots de passe.
//! L'adresse de la boîte est liée au chiffré (données associées) : on ne peut pas recopier le
//! secret d'une boîte sur une autre.

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use anyhow::{Context, Result, anyhow, bail};

const TAILLE_NONCE: usize = 12;

fn cle() -> Result<Aes256Gcm> {
    let hex = std::env::var("CLE_CHIFFREMENT").context("variable CLE_CHIFFREMENT manquante")?;
    let octets = decoder_hex(hex.trim())?;
    if octets.len() != 32 {
        bail!("CLE_CHIFFREMENT doit faire 32 octets (64 caractères hexadécimaux)");
    }
    Aes256Gcm::new_from_slice(&octets).map_err(|e| anyhow!("clé invalide : {e}"))
}

fn decoder_hex(s: &str) -> Result<Vec<u8>> {
    if s.len() % 2 != 0 {
        bail!("hexadécimal de longueur impaire");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).context("caractère non hexadécimal"))
        .collect()
}

/// Renvoie nonce ‖ chiffré.
pub fn chiffrer(adresse: &str, secret: &str) -> Result<Vec<u8>> {
    let mut nonce = [0u8; TAILLE_NONCE];
    rand::fill(&mut nonce[..]);
    let chiffre = cle()?
        .encrypt(
            &Nonce::try_from(&nonce[..]).map_err(|_| anyhow!("nonce invalide"))?,
            Payload { msg: secret.as_bytes(), aad: adresse.as_bytes() },
        )
        .map_err(|_| anyhow!("échec du chiffrement"))?;
    Ok([nonce.as_slice(), &chiffre].concat())
}

pub fn dechiffrer(adresse: &str, blob: &[u8]) -> Result<String> {
    if blob.len() <= TAILLE_NONCE {
        bail!("secret stocké trop court");
    }
    let (nonce, chiffre) = blob.split_at(TAILLE_NONCE);
    let clair = cle()?
        .decrypt(
            &Nonce::try_from(nonce).map_err(|_| anyhow!("nonce invalide"))?,
            Payload { msg: chiffre, aad: adresse.as_bytes() },
        )
        .map_err(|_| anyhow!("impossible de déchiffrer le mot de passe de {adresse} (CLE_CHIFFREMENT changée ?)"))?;
    String::from_utf8(clair).context("mot de passe déchiffré invalide")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn avec_cle() {
        // SAFETY : les tests de ce module utilisent tous la même valeur.
        unsafe { std::env::set_var("CLE_CHIFFREMENT", "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff") };
    }

    #[test]
    fn aller_retour() {
        avec_cle();
        let blob = chiffrer("a@gmail.com", "abcd efgh ijkl mnop").unwrap();
        assert_eq!(dechiffrer("a@gmail.com", &blob).unwrap(), "abcd efgh ijkl mnop");
        // Deux chiffrements du même secret diffèrent (nonce aléatoire).
        assert_ne!(blob, chiffrer("a@gmail.com", "abcd efgh ijkl mnop").unwrap());
    }

    #[test]
    fn lie_a_l_adresse() {
        avec_cle();
        let blob = chiffrer("a@gmail.com", "secret").unwrap();
        assert!(dechiffrer("b@gmail.com", &blob).is_err());
    }
}
