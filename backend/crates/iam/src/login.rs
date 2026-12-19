//! Connexion e-mail + mot de passe : clé de limitation de tentatives (US-02-02,
//! FR-AUTH-001).
//!
//! La limitation est indexée sur le hachage SHA-256 de l'adresse e-mail
//! normalisée (jamais l'adresse en clair), ce qui évite de stocker de la PII
//! dans la table de compteurs et rend le comportement identique que le compte
//! existe ou non (non-énumération).

use sha2::{Digest, Sha256};

/// Préfixe de domaine de la clé de limitation (évite toute collision avec
/// d'autres usages de SHA-256).
pub const LOGIN_THROTTLE_KEY_PREFIX: &str = "login:";

/// Hachage SHA-256 hexadécimal (64 caractères) de l'adresse e-mail normalisée.
pub fn login_throttle_key(normalized_email: &str) -> String {
    let mut hacheur = Sha256::new();
    hacheur.update(LOGIN_THROTTLE_KEY_PREFIX.as_bytes());
    hacheur.update(normalized_email.as_bytes());
    hex::encode(hacheur.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_cle_est_un_hachage_stable_sans_email_en_clair() {
        let cle = login_throttle_key("admin@ecole.rdc");
        assert_eq!(cle.len(), 64);
        assert!(cle.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(!cle.contains("admin"));
        assert!(!cle.contains("ecole"));
        assert_eq!(cle, login_throttle_key("admin@ecole.rdc"));
    }

    #[test]
    fn deux_emails_distincts_donnent_deux_cles_distinctes() {
        let a = login_throttle_key("a@ecole.rdc");
        let b = login_throttle_key("b@ecole.rdc");
        assert_ne!(a, b);
    }
}
