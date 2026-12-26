//! Domaine IAM — socle d'authentification : politique de mot de passe,
//! hachage Argon2id, jetons d'invitation (US-02-01), clé de limitation de
//! connexion (US-02-02), jeton de vérification d'e-mail (US-02-03),
//! jeton de réinitialisation de mot de passe (US-02-07), normalisation
//! d'e-mail, codes de rôle prévu et catalogue de permissions / rôles système
//! (US-03-01), portées contextuelles des rôles (US-03-03) et anti-escalade
//! de privilèges (US-03-04).
//!
//! Le module est volontairement pur (aucune I/O, aucun accès base) : il est
//! partagé par l'API (endpoints d'invitation, d'activation, de connexion et
//! de vérification d'e-mail) et testable sans dépendance externe. Les accès
//! aux tables métier restent dans `api` via `tenant_db::TenantDb` (RLS,
//! US-04-01).

pub mod appareil;
pub mod email_verification;
pub mod escalade;
pub mod invitation;
pub mod login;
pub mod mfa;
pub mod password;
pub mod password_reset;
pub mod portee;
pub mod rbac;
pub mod session;

pub use appareil::{LONGUEUR_MAX_AGENT, extraire_ip_client, libelle_appareil, normaliser_agent};
pub use email_verification::{
    EMAIL_VERIFICATION_EXPIRATION_HOURS, generate_email_verification_token,
};
pub use escalade::{
    DroitsActeur, EcartEscalade, RoleDetenu, portee_acteur_couvre_cible, portee_couvre_attribution,
    verifier_attribution,
};
pub use invitation::{
    DEFAULT_EXPIRATION_HOURS, EmailError, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    generate_invitation_token, hash_token, normalize_email, token_tenant, validate_role_code,
};
pub use login::{LOGIN_THROTTLE_KEY_PREFIX, login_throttle_key};
pub use mfa::{
    MFA_ISSUER, MFA_RECOVERY_CODE_COUNT, MFA_TOTP_DIGITS, MFA_TOTP_PERIOD_SECONDS, MFA_TOTP_WINDOW,
    MfaCryptoError, chiffrer_secret, construire_uri_otpauth, dechiffrer_secret, decoder_base32,
    deriver_cle_mfa, encoder_base32, est_format_code_totp, generer_code_totp,
    generer_codes_secours, generer_secret_totp, hacher_code_secours, normaliser_code_secours,
    verifier_code_totp,
};
pub use password::{
    MAX_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH, PasswordViolation, empreinte_mot_de_passe,
    hash_password, validate_password, verify_password, verify_password_or_dummy,
};
pub use password_reset::{PASSWORD_RESET_EXPIRATION_MINUTES, generate_password_reset_token};
pub use portee::{
    PorteeCible, Refus, RessourcePortee, TypePortee, autoriser, portee_couvre, portee_couvre_cible,
};
pub use rbac::{
    PERMISSIONS_PRD, PREFIXE_DOMAINE_SAAS, ROLES_SAAS, ROLES_SYSTEME, est_permission_saas,
    est_permission_valide, est_role_saas_reserve, est_role_systeme, niveaux_proposes,
    octroi_sensible, role_demande_portee,
};
pub use session::{
    ACCESS_TOKEN_TTL_SECONDS, AccessClaims, DOWNLOAD_LINK_TTL_SECONDS, DownloadClaims,
    MFA_CHALLENGE_TTL_SECONDS, MFA_ENROLLMENT_TTL_SECONDS, MfaTicketClaims,
    REFRESH_TOKEN_TTL_SECONDS, SCHOOL_EXIT_TTL_SECONDS, SELECTION_TICKET_TTL_SECONDS,
    STEP_UP_TTL_SECONDS, SchoolExitClaims, SelectionClaims, StepUpClaims, TokenError,
    est_format_jeton_de_rafraichissement_valide, generate_refresh_token, hmac_sha256,
    sign_access_token, sign_download_token, sign_mfa_challenge_ticket, sign_mfa_enrollment_ticket,
    sign_school_exit_ticket, sign_selection_ticket, sign_step_up_token, verify_access_token,
    verify_download_token, verify_mfa_challenge_ticket, verify_mfa_enrollment_ticket,
    verify_school_exit_ticket, verify_selection_ticket, verify_step_up_token,
};
