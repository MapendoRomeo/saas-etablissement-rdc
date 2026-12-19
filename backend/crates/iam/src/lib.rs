//! Domaine IAM — socle d'authentification : politique de mot de passe,
//! hachage Argon2id, jetons d'invitation (US-02-01), clé de limitation de
//! connexion (US-02-02), jeton de vérification d'e-mail (US-02-03),
//! jeton de réinitialisation de mot de passe (US-02-07), normalisation
//! d'e-mail et codes de rôle prévu.
//!
//! Le module est volontairement pur (aucune I/O, aucun accès base) : il est
//! partagé par l'API (endpoints d'invitation, d'activation, de connexion et
//! de vérification d'e-mail) et testable sans dépendance externe. Les accès
//! aux tables métier restent dans `api` via `tenant_db::TenantDb` (RLS,
//! US-04-01).

pub mod appareil;
pub mod email_verification;
pub mod invitation;
pub mod login;
pub mod password;
pub mod password_reset;
pub mod session;

pub use appareil::{LONGUEUR_MAX_AGENT, extraire_ip_client, libelle_appareil, normaliser_agent};
pub use email_verification::{
    EMAIL_VERIFICATION_EXPIRATION_HOURS, generate_email_verification_token,
};
pub use invitation::{
    DEFAULT_EXPIRATION_HOURS, EmailError, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    generate_invitation_token, hash_token, normalize_email, token_tenant, validate_role_code,
};
pub use login::{LOGIN_THROTTLE_KEY_PREFIX, login_throttle_key};
pub use password::{
    MAX_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH, PasswordViolation, hash_password, validate_password,
    verify_password, verify_password_or_dummy,
};
pub use password_reset::{PASSWORD_RESET_EXPIRATION_MINUTES, generate_password_reset_token};
pub use session::{
    ACCESS_TOKEN_TTL_SECONDS, AccessClaims, REFRESH_TOKEN_TTL_SECONDS,
    SELECTION_TICKET_TTL_SECONDS, SelectionClaims, TokenError,
    est_format_jeton_de_rafraichissement_valide, generate_refresh_token, sign_access_token,
    sign_selection_ticket, verify_access_token, verify_selection_ticket,
};
