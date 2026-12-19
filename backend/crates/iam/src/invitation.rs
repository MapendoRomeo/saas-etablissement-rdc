//! Invitations : jeton opaque préfixé par le tenant, hachage SHA-256 au repos
//! (architecture § 13.2), normalisation d'e-mail et validation du rôle prévu.
//!
//! Format du jeton (secret à usage unique remis à l'invité) :
//! `{tenant_id}.{secret}` où `secret` est 64 caractères hexadécimaux issus de
//! deux UUIDv4 (≈ 244 bits d'entropie). Seul le hachage SHA-256 hexadécimal
//! (64 caractères) est stocké en base (`tenant_invitations.token_hash`).
//!
//! Le préfixe `tenant_id` sert uniquement à ouvrir le contexte RLS du tenant
//! concerné pour retrouver l'invitation par son hachage : un jeton d'un autre
//! tenant ne trouve rien (404 générique) et aucune donnée n'est lisible hors
//! du contexte vérifié.

use std::fmt;

use kernel::TenantId;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Durée de validité par défaut d'une invitation : 72 heures.
pub const DEFAULT_EXPIRATION_HOURS: i64 = 72;
/// Borne basse de la durée de validité.
pub const MIN_EXPIRATION_HOURS: i64 = 1;
/// Borne haute de la durée de validité (30 jours).
pub const MAX_EXPIRATION_HOURS: i64 = 24 * 30;

/// Erreur de validation d'une adresse e-mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailError {
    Vide,
    TropLongue,
    Format,
}

impl fmt::Display for EmailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vide => write!(f, "L'adresse e-mail est obligatoire."),
            Self::TropLongue => write!(
                f,
                "L'adresse e-mail est trop longue (254 caractères maximum)."
            ),
            Self::Format => write!(f, "L'adresse e-mail n'est pas valide."),
        }
    }
}

/// Normalise une adresse e-mail (espaces retirés, minuscules) et la valide :
/// une seule `@`, parties non vides, un point dans le domaine.
pub fn normalize_email(email: &str) -> Result<String, EmailError> {
    let normalisee = email.trim().to_lowercase();
    if normalisee.is_empty() {
        return Err(EmailError::Vide);
    }
    if normalisee.chars().count() > 254 {
        return Err(EmailError::TropLongue);
    }
    let mut parties = normalisee.split('@');
    let (Some(local), Some(domaine), None) = (parties.next(), parties.next(), parties.next())
    else {
        return Err(EmailError::Format);
    };
    let local_valide = !local.is_empty()
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && !local.chars().any(char::is_whitespace);
    let domaine_valide = domaine.len() >= 3
        && domaine.contains('.')
        && !domaine.starts_with('.')
        && !domaine.ends_with('.')
        && !domaine.contains("..")
        && !domaine.chars().any(char::is_whitespace);
    if local_valide && domaine_valide {
        Ok(normalisee)
    } else {
        Err(EmailError::Format)
    }
}

/// Valide le format d'un code de rôle prévu (`ENSEIGNANT`, `DIRECTEUR`…).
///
/// Le catalogue des rôles système et leurs permissions sont livrés par
/// US-03-01 (`crate::rbac`) ; cette validation borne le format stocké. La
/// création d'invitation refuse par ailleurs les codes réservés à la
/// plateforme SaaS (`rbac::est_role_saas_reserve`).
pub fn validate_role_code(role_code: &str) -> bool {
    let mut caracteres = role_code.chars();
    let Some(premier) = caracteres.next() else {
        return false;
    };
    if !premier.is_ascii_uppercase() {
        return false;
    }
    let longueur = role_code.len();
    (2..=64).contains(&longueur)
        && caracteres.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Hachage SHA-256 hexadécimal d'un jeton brut (64 caractères).
pub fn hash_token(raw_token: &str) -> String {
    let digest = Sha256::digest(raw_token.as_bytes());
    hex::encode(digest)
}

/// Génère un jeton d'invitation `{tenant_id}.{secret}` et son hachage.
///
/// Retourne `(jeton_brut, hachage)` : le jeton brut n'est affiché qu'une fois
/// au créateur de l'invitation, seul le hachage est persisté.
pub fn generate_invitation_token(tenant_id: TenantId) -> (String, String) {
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let raw = format!("{tenant_id}.{secret}");
    let hash = hash_token(&raw);
    (raw, hash)
}

/// Extrait le tenant porté par le préfixe d'un jeton brut, si le format est
/// celui attendu (`{uuid}.{64 hexadécimaux}`). Ne prouve rien à lui seul : la
/// validation finale est la correspondance du hachage dans ce tenant.
pub fn token_tenant(raw_token: &str) -> Option<TenantId> {
    let (prefixe, secret) = raw_token.trim().split_once('.')?;
    if secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    prefixe.parse::<TenantId>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_emails_sont_normalises_et_valides() {
        assert_eq!(
            normalize_email("  Admin@Ecole.RDC "),
            Ok("admin@ecole.rdc".to_string())
        );
        for invalide in [
            "",
            "   ",
            "sans-arobase",
            "a@b",
            "@ecole.rdc",
            "a@@b.rdc",
            "a @b.rdc",
            "a@b..rdc",
            ".a@b.rdc",
        ] {
            assert!(
                normalize_email(invalide).is_err(),
                "e-mail invalide accepté : {invalide:?}"
            );
        }
        let long = format!("{}@ecole.rdc", "a".repeat(250));
        assert_eq!(normalize_email(&long), Err(EmailError::TropLongue));
    }

    #[test]
    fn le_role_prevu_est_borne_par_un_format_strict() {
        for valide in ["DIRECTEUR", "ENSEIGNANT", "SUPER_COMPTABLE", "ROLE_2"] {
            assert!(validate_role_code(valide), "rôle valide refusé : {valide}");
        }
        for invalide in [
            "",
            "D",
            "directeur",
            "Directeur",
            "1ROLE",
            "ROLE-1",
            "ROLE 1",
            &"A".repeat(65),
        ] {
            assert!(
                !validate_role_code(invalide),
                "rôle invalide accepté : {invalide:?}"
            );
        }
    }

    #[test]
    fn le_jeton_est_prefixe_par_le_tenant_et_seul_le_hachage_est_stable() {
        let tenant = TenantId::new();
        let (brut, hash) = generate_invitation_token(tenant);
        assert!(brut.starts_with(&format!("{tenant}.")));
        assert_eq!(token_tenant(&brut), Some(tenant));
        assert_eq!(hash, hash_token(&brut));
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(
            !brut.contains(&hash),
            "le hachage ne doit pas contenir le jeton"
        );
        assert_ne!(hash, brut);

        let (autre, _) = generate_invitation_token(tenant);
        assert_ne!(brut, autre);
    }

    #[test]
    fn un_jeton_mal_forme_ne_donne_pas_de_tenant() {
        let tenant = TenantId::new();
        for invalide in [
            "",
            &tenant.to_string(),
            &format!("{tenant}.secret-trop-court"),
            &format!("{tenant}.{}", "z".repeat(64)),
            &format!("pas-un-uuid.{}", "a".repeat(64)),
            &format!("{tenant}.{}", "a".repeat(64) + "b"),
        ] {
            assert!(
                token_tenant(invalide).is_none(),
                "jeton invalide accepté : {invalide:?}"
            );
        }
    }
}
