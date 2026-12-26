//! Politique de mot de passe et hachage Argon2id (architecture § 7.2 :
//! « Argon2id, paramètres calibrés, longueur minimale 12 »).

use std::fmt;
use std::sync::LazyLock;

use argon2::{Argon2, PasswordHasher, PasswordVerifier};

use crate::invitation::hash_token;

/// Longueur minimale d'un mot de passe (architecture § 7.2).
pub const MIN_PASSWORD_LENGTH: usize = 12;
/// Longueur maximale acceptée (borne le coût de hachage et l'abus d'entrée).
pub const MAX_PASSWORD_LENGTH: usize = 128;

/// Règle de politique de mot de passe non respectée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordViolation {
    TropCourt { minimum: usize },
    TropLong { maximum: usize },
    SansLettre,
    SansChiffre,
}

impl fmt::Display for PasswordViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TropCourt { minimum } => {
                write!(
                    f,
                    "Le mot de passe doit contenir au moins {minimum} caractères."
                )
            }
            Self::TropLong { maximum } => {
                write!(
                    f,
                    "Le mot de passe ne doit pas dépasser {maximum} caractères."
                )
            }
            Self::SansLettre => write!(f, "Le mot de passe doit contenir au moins une lettre."),
            Self::SansChiffre => write!(f, "Le mot de passe doit contenir au moins un chiffre."),
        }
    }
}

/// Valide un mot de passe selon les règles : 12 à 128 caractères, au moins une
/// lettre et un chiffre. Renvoie toutes les violations (messages français).
pub fn validate_password(password: &str) -> Result<(), Vec<PasswordViolation>> {
    let mut violations = Vec::new();
    let length = password.chars().count();
    if length < MIN_PASSWORD_LENGTH {
        violations.push(PasswordViolation::TropCourt {
            minimum: MIN_PASSWORD_LENGTH,
        });
    }
    if length > MAX_PASSWORD_LENGTH {
        violations.push(PasswordViolation::TropLong {
            maximum: MAX_PASSWORD_LENGTH,
        });
    }
    if !password.chars().any(char::is_alphabetic) {
        violations.push(PasswordViolation::SansLettre);
    }
    if !password.chars().any(|c| c.is_ascii_digit()) {
        violations.push(PasswordViolation::SansChiffre);
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Hache un mot de passe avec Argon2id et un sel aléatoire (getrandom).
pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
}

/// Vérifie un mot de passe contre un hachage PHC (Argon2id).
///
/// Toute erreur de format ou de vérification retourne `false` : aucun détail
/// interne n'est exposé.
pub fn verify_password(password: &str, password_hash: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), password_hash)
        .is_ok()
}

/// Hachage factice Argon2id (calculé une seule fois) vérifié lorsque le compte
/// est inconnu ou que le hachage stocké est inexploitable.
static HACHAGE_FACTICE: LazyLock<String> = LazyLock::new(|| {
    hash_password("MotDePasseFacticeArgon2id2026").expect("hachage factice Argon2id")
});

/// Vérifie un mot de passe même en l'absence de compte : un hachage factice de
/// coût Argon2id équivalent est vérifié pour ne pas révéler l'existence d'un
/// compte par le temps de réponse (US-02-02, non-énumération).
pub fn verify_password_or_dummy(password: &str, password_hash: Option<&str>) -> bool {
    match password_hash {
        Some(hash) if hash.starts_with("$argon2id$") => verify_password(password, hash),
        _ => {
            let _ = verify_password(password, &HACHAGE_FACTICE);
            false
        }
    }
}

/// Empreinte courte d'un mot de passe haché, sans rien en révéler. Les tickets de
/// connexion portent celle du mot de passe qui les a obtenus. Même calcul que
/// `iam_empreinte_mot_de_passe` (migration 0054).
pub fn empreinte_mot_de_passe(hache: &str) -> String {
    hash_token(hache)[..16].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_longueur_minimale_est_de_douze_caracteres() {
        assert!(validate_password("Abcdefgh1234").is_ok());
        let violations = validate_password("Abcdefgh123").expect_err("11 caractères refusés");
        assert!(violations.contains(&PasswordViolation::TropCourt {
            minimum: MIN_PASSWORD_LENGTH
        }));
        let message = violations[0].to_string();
        assert!(message.contains("12"));
    }

    #[test]
    fn un_mot_de_passe_doit_contenir_lettre_et_chiffre() {
        assert!(
            validate_password("123456789012")
                .unwrap_err()
                .contains(&PasswordViolation::SansLettre)
        );
        assert!(
            validate_password("abcdefghijkl")
                .unwrap_err()
                .contains(&PasswordViolation::SansChiffre)
        );
        assert!(
            validate_password("")
                .unwrap_err()
                .contains(&PasswordViolation::TropCourt {
                    minimum: MIN_PASSWORD_LENGTH
                })
        );
    }

    #[test]
    fn un_mot_de_passe_trop_long_est_refuse() {
        let trop_long = format!("A1{}", "a".repeat(MAX_PASSWORD_LENGTH));
        let violations = validate_password(&trop_long).expect_err("au-delà de 128 caractères");
        assert!(violations.contains(&PasswordViolation::TropLong {
            maximum: MAX_PASSWORD_LENGTH
        }));
    }

    #[test]
    fn le_hachage_argon2id_verifie_le_mot_de_passe() {
        let hash = hash_password("MotDePasse2026!").expect("hachage Argon2id");
        assert!(
            hash.starts_with("$argon2id$"),
            "algorithme attendu Argon2id : {hash}"
        );
        assert!(!hash.contains("MotDePasse2026"));
        assert!(verify_password("MotDePasse2026!", &hash));
        assert!(!verify_password("AutreMotDePasse2026!", &hash));
        assert!(!verify_password("MotDePasse2026!", "hachage-invalide"));
    }

    #[test]
    fn deux_hachages_du_meme_mot_de_passe_different_par_le_sel() {
        let premier = hash_password("MotDePasse2026!").expect("hachage");
        let second = hash_password("MotDePasse2026!").expect("hachage");
        assert_ne!(premier, second);
        assert!(verify_password("MotDePasse2026!", &premier));
        assert!(verify_password("MotDePasse2026!", &second));
    }

    #[test]
    fn la_verification_avec_hachage_factice_ne_divulgue_jamais_de_succes() {
        let hash = hash_password("MotDePasse2026!").expect("hachage");
        assert!(verify_password_or_dummy("MotDePasse2026!", Some(&hash)));
        assert!(!verify_password_or_dummy(
            "AutreMotDePasse2026!",
            Some(&hash)
        ));
        assert!(!verify_password_or_dummy("MotDePasse2026!", None));
        assert!(!verify_password_or_dummy(
            "MotDePasse2026!",
            Some("hachage-invalide")
        ));
    }

    #[test]
    fn l_empreinte_suit_le_mot_de_passe_hache_sans_le_contenir() {
        let hache = hash_password("MotDePasse2026").expect("hachage");
        let empreinte = empreinte_mot_de_passe(&hache);
        assert_eq!(empreinte.len(), 16);
        assert_eq!(empreinte, empreinte_mot_de_passe(&hache));
        assert!(!hache.contains(&empreinte));
        // Le même mot de passe, choisi de nouveau, compte comme un changement.
        let encore = hash_password("MotDePasse2026").expect("hachage");
        assert_ne!(empreinte, empreinte_mot_de_passe(&encore));
    }
}
