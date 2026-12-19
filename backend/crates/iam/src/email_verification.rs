//! Vérification d'adresse e-mail (US-02-03, FR-AUTH-005, UX-AUTH-06) : jeton
//! opaque à usage unique, haché SHA-256 au repos et expirant.
//!
//! Format du jeton (secret à usage unique remis dans le lien e-mail) :
//! 64 caractères hexadécimaux issus de deux UUIDv4 (≈ 244 bits d'entropie).
//! Contrairement au jeton d'invitation, il n'est pas préfixé par un tenant :
//! le compte global `users` et la table de plateforme `email_verifications`
//! ne sont pas rattachés à un établissement. Seul le hachage SHA-256
//! hexadécimal (64 caractères) est stocké en base
//! (`email_verifications.token_hash`).

use uuid::Uuid;

use crate::invitation::hash_token;

/// Durée de validité d'un jeton de vérification d'e-mail : 24 heures.
pub const EMAIL_VERIFICATION_EXPIRATION_HOURS: i64 = 24;

/// Génère un jeton de vérification d'e-mail et son hachage.
///
/// Retourne `(jeton_brut, hachage)` : le jeton brut n'est remis que dans
/// l'e-mail de vérification, seul le hachage est persisté.
pub fn generate_email_verification_token() -> (String, String) {
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let hash = hash_token(&secret);
    (secret, hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_jeton_est_opaque_hache_et_distinct_a_chaque_emission() {
        let (brut, hash) = generate_email_verification_token();
        assert_eq!(brut.len(), 64);
        assert!(brut.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(hash, hash_token(&brut));
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(hash, brut);
        assert!(
            !brut.contains(&hash),
            "le hachage ne doit pas contenir le jeton"
        );

        let (autre, autre_hash) = generate_email_verification_token();
        assert_ne!(brut, autre);
        assert_ne!(hash, autre_hash);
    }
}
