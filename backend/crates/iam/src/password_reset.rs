//! Réinitialisation de mot de passe oublié (US-02-07, FR-AUTH-004,
//! UX-AUTH-05) : jeton opaque à usage unique, haché SHA-256 au repos et
//! expirant rapidement.
//!
//! Format du jeton (secret à usage unique remis dans le lien e-mail) :
//! 64 caractères hexadécimaux issus de deux UUIDv4 (≈ 244 bits d'entropie).
//! Comme pour la vérification d'e-mail, il n'est pas préfixé par un tenant :
//! le compte global `users` et la table de plateforme
//! `password_reset_tokens` ne sont pas rattachés à un établissement. Seul le
//! hachage SHA-256 hexadécimal (64 caractères) est stocké en base
//! (`password_reset_tokens.token_hash`).

use uuid::Uuid;

use crate::invitation::hash_token;

/// Durée de validité d'un jeton de réinitialisation de mot de passe :
/// 60 minutes (expiration courte, architecture § 7.2).
pub const PASSWORD_RESET_EXPIRATION_MINUTES: i64 = 60;

/// Génère un jeton de réinitialisation de mot de passe et son hachage.
///
/// Retourne `(jeton_brut, hachage)` : le jeton brut n'est remis que dans
/// l'e-mail de réinitialisation, seul le hachage est persisté.
pub fn generate_password_reset_token() -> (String, String) {
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let hash = hash_token(&secret);
    (secret, hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_jeton_de_reinitialisation_est_opaque_hache_et_distinct_a_chaque_emission() {
        let (brut, hash) = generate_password_reset_token();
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

        let (autre, autre_hash) = generate_password_reset_token();
        assert_ne!(brut, autre);
        assert_ne!(hash, autre_hash);
    }

    #[test]
    fn la_validite_du_jeton_de_reinitialisation_est_courte() {
        const {
            assert!(
                PASSWORD_RESET_EXPIRATION_MINUTES
                    < crate::email_verification::EMAIL_VERIFICATION_EXPIRATION_HOURS * 60,
                "le jeton de réinitialisation doit expirer plus vite que la vérification d'e-mail"
            );
        }
        assert_eq!(PASSWORD_RESET_EXPIRATION_MINUTES, 60);
    }
}
