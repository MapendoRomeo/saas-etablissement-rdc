//! Domaine IAM — socle d'authentification (US-02-01) : politique de mot de
//! passe, hachage Argon2id, jetons d'invitation, normalisation d'e-mail et
//! codes de rôle prévu.
//!
//! Le module est volontairement pur (aucune I/O, aucun accès base) : il est
//! partagé par l'API (endpoints d'invitation et d'activation) et testable
//! sans dépendance externe. Les accès aux tables métier restent dans `api`
//! via `tenant_db::TenantDb` (RLS, US-04-01).

pub mod invitation;
pub mod login;
pub mod password;

pub use invitation::{
    DEFAULT_EXPIRATION_HOURS, EmailError, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    generate_invitation_token, hash_token, normalize_email, token_tenant, validate_role_code,
};
pub use login::{LOGIN_THROTTLE_KEY_PREFIX, login_throttle_key};
pub use password::{
    MAX_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH, PasswordViolation, hash_password, validate_password,
    verify_password, verify_password_or_dummy,
};
