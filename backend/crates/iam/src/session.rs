//! Sessions authentifiées et contexte tenant (US-02-04, US-02-05,
//! FR-IAM-002, FR-AUTH-008, FR-AUTH-002, architecture § 7.2).
//!
//! Ce module est volontairement pur (aucune I/O, aucun accès base) :
//! * jetons d'accès JWT HS256 courts (15 minutes) portant `sub` (utilisateur),
//!   `sid` (session), `tenant_id` (établissement actif), `ver` (version de
//!   session), `jti`, `iat`, `exp` et un type `access` ;
//! * tickets de sélection courts (5 minutes, type `tenant_selection`) émis
//!   après une connexion multi-établissement avant le choix du tenant ;
//! * liens de téléchargement (5 minutes, type `download`) vers un seul document,
//!   émis pour la session qui les demande ;
//! * tickets de sortie (30 minutes, type `school_exit`) remis au propriétaire d'une
//!   école fermée : ils n'ouvrent que la copie de ses données, jamais une session ;
//! * jetons de rafraîchissement opaques (256 bits, 64 caractères hexadécimaux
//!   issus de deux UUIDv4) dont seul le hachage SHA-256 est stocké en base ;
//!   ils tournent à chaque rafraîchissement et la réutilisation d'un ancien
//!   jeton révoque la famille (`iam_rafraichir_session`, US-02-05).
//!
//! Un ticket porte l'empreinte du mot de passe qui l'a obtenu : l'API le refuse
//! dès que le compte en a un autre.
//!
//! La signature est vérifiée en temps constant avant toute lecture des
//! claims ; le type de jeton empêche d'utiliser un ticket de sélection comme
//! jeton d'accès (et inversement). La présence de `sid`/`ver` permet au
//! serveur de refuser immédiatement un jeton dont la session a été révoquée
//! ou dont l'appartenance n'est plus active.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kernel::TenantId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::invitation::hash_token;

/// Durée de vie d'un jeton d'accès : 15 minutes (architecture § 7.2).
pub const ACCESS_TOKEN_TTL_SECONDS: i64 = 15 * 60;
/// Durée de vie d'un ticket de sélection d'établissement : 5 minutes
/// (UX-AUTH-02 : « ticket de sélection court »).
pub const SELECTION_TICKET_TTL_SECONDS: i64 = 5 * 60;
/// Durée de vie d'un jeton de rafraîchissement (session absolue) : 30 jours.
pub const REFRESH_TOKEN_TTL_SECONDS: i64 = 30 * 24 * 60 * 60;
/// Durée de vie d'un ticket de défi MFA (connexion) : 5 minutes.
pub const MFA_CHALLENGE_TTL_SECONDS: i64 = 5 * 60;
/// Durée de vie d'un ticket d'enrôlement MFA forcé (rôle sensible sans MFA) :
/// 10 minutes (le temps de scanner le QR code et de confirmer un code).
pub const MFA_ENROLLMENT_TTL_SECONDS: i64 = 10 * 60;
/// Durée de vie d'un jeton de step-up (réauthentification pour une action
/// sensible, UX-AUTH-09, architecture § 7.4) : 5 minutes.
pub const STEP_UP_TTL_SECONDS: i64 = 5 * 60;
/// Durée de vie d'un lien de téléchargement (US-12-06, US-14-06) : 5 minutes,
/// comme les adresses signées des fichiers déposés.
pub const DOWNLOAD_LINK_TTL_SECONDS: i64 = 5 * 60;

/// Durée de vie d'un ticket de sortie : préparer la copie d'une école prend quelques
/// minutes, et ses fichiers se téléchargent un par un.
pub const SCHOOL_EXIT_TTL_SECONDS: i64 = 30 * 60;

const TAILLE_MINIMALE_SECRET: usize = 32;

/// Claims du jeton d'accès (`typ = access`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessClaims {
    /// Identifiant de l'utilisateur (`sub`).
    pub sub: Uuid,
    /// Identifiant de la session serveur (`sid`).
    pub sid: Uuid,
    /// Établissement actif de la session (`tenant_id`).
    pub tenant_id: TenantId,
    /// Version de session vérifiée en base (`ver`).
    pub ver: i64,
    /// Identifiant unique du jeton (`jti`).
    pub jti: Uuid,
    /// Émission (secondes Unix).
    pub iat: i64,
    /// Expiration (secondes Unix).
    pub exp: i64,
}

/// Claims du ticket de sélection d'établissement (`typ = tenant_selection`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionClaims {
    /// Identifiant de l'utilisateur (`sub`).
    pub sub: Uuid,
    /// Empreinte du mot de passe qui a obtenu le ticket (`cred`).
    pub empreinte: String,
    /// Identifiant unique du ticket (`jti`).
    pub jti: Uuid,
    /// Émission (secondes Unix).
    pub iat: i64,
    /// Expiration (secondes Unix).
    pub exp: i64,
}

/// Claims d'un ticket MFA court (`typ = mfa_challenge` ou `mfa_enrollment`),
/// remis après la vérification du mot de passe avant la validation du second
/// facteur ou l'enrôlement forcé. Le ticket n'ouvre aucune session : il est
/// consommé une seule fois côté serveur (`mfa_challenges` pour le défi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MfaTicketClaims {
    /// Identifiant de l'utilisateur (`sub`).
    pub sub: Uuid,
    /// Empreinte du mot de passe qui a obtenu le ticket (`cred`).
    pub empreinte: String,
    /// Remplacement autorisé par la plateforme que ce ticket mène à bien (`rpl`) ;
    /// absent d'une activation.
    pub remplacement: Option<Uuid>,
    /// Identifiant unique du ticket (`jti`).
    pub jti: Uuid,
    /// Émission (secondes Unix).
    pub iat: i64,
    /// Expiration (secondes Unix).
    pub exp: i64,
}

/// Claims d'un jeton de step-up (`typ = step_up`) : réauthentification
/// récente (mot de passe ou MFA) liée à une session, un établissement et un
/// utilisateur précis, transmise en en-tête `X-Step-Up-Token` pour une action
/// sensible (UX-AUTH-09, architecture § 7.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepUpClaims {
    /// Identifiant de l'utilisateur (`sub`).
    pub sub: Uuid,
    /// Identifiant de la session serveur (`sid`).
    pub sid: Uuid,
    /// Établissement actif de la session (`tenant_id`).
    pub tenant_id: TenantId,
    /// Identité confirmée par un code du second facteur ou un code de secours, non
    /// par le mot de passe (`mfa`).
    pub par_code: bool,
    /// Identifiant unique du jeton (`jti`).
    pub jti: Uuid,
    /// Émission (secondes Unix).
    pub iat: i64,
    /// Expiration (secondes Unix).
    pub exp: i64,
}

/// Claims d'un lien de téléchargement (`typ = download`) : un seul document,
/// pour la session qui l'a demandé. Il n'accorde aucun droit : l'API revérifie la
/// session et le droit à l'usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadClaims {
    /// Identifiant de l'utilisateur (`sub`).
    pub sub: Uuid,
    /// Identifiant de la session serveur (`sid`).
    pub sid: Uuid,
    /// Établissement actif de la session (`tenant_id`).
    pub tenant_id: TenantId,
    /// Version de session vérifiée en base (`ver`).
    pub ver: i64,
    /// Chemin d'API du document (`path`).
    pub path: String,
    /// Émission (secondes Unix).
    pub iat: i64,
    /// Expiration (secondes Unix).
    pub exp: i64,
}

/// Claims d'un ticket de sortie (`typ = school_exit`) : le propriétaire d'une école
/// suspendue ou archivée vient de prouver son identité. L'API revérifie à chaque usage
/// que le compte possède encore une école fermée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchoolExitClaims {
    /// Identifiant de l'utilisateur (`sub`).
    pub sub: Uuid,
    /// Empreinte du mot de passe, et du second facteur s'il a servi (`cred`).
    pub empreinte: String,
    /// Émission (secondes Unix).
    pub iat: i64,
    /// Expiration (secondes Unix).
    pub exp: i64,
}

/// Erreur de vérification d'un jeton (message générique côté API).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenError {
    /// Secret de signature absent ou trop court (< 32 octets).
    SecretInvalide,
    /// Structure, encodage ou champs invalides.
    Format,
    /// Signature HMAC-SHA256 non conforme.
    Signature,
    /// En-tête JWT non conforme (`alg`/`typ`).
    Header,
    /// Type de jeton inattendu (accès vs sélection).
    Type,
    /// Jeton expiré.
    Expired,
}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SecretInvalide => write!(f, "secret de signature absent ou trop court"),
            Self::Format => write!(f, "jeton mal formé"),
            Self::Signature => write!(f, "signature du jeton invalide"),
            Self::Header => write!(f, "en-tête du jeton invalide"),
            Self::Type => write!(f, "type de jeton inattendu"),
            Self::Expired => write!(f, "jeton expiré"),
        }
    }
}

impl std::error::Error for TokenError {}

/// HMAC-SHA-256 (RFC 2104).
pub fn hmac_sha256(cle: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOC: usize = 64;
    let mut cle_bloc = [0u8; BLOC];
    if cle.len() > BLOC {
        let hache = Sha256::digest(cle);
        cle_bloc[..32].copy_from_slice(&hache);
    } else {
        cle_bloc[..cle.len()].copy_from_slice(cle);
    }

    let mut ipad = [0x36u8; BLOC];
    let mut opad = [0x5cu8; BLOC];
    for index in 0..BLOC {
        ipad[index] ^= cle_bloc[index];
        opad[index] ^= cle_bloc[index];
    }

    let mut interne = Sha256::new();
    interne.update(ipad);
    interne.update(message);
    let digest_interne = interne.finalize();

    let mut externe = Sha256::new();
    externe.update(opad);
    externe.update(digest_interne);
    let digest_externe = externe.finalize();

    let mut sortie = [0u8; 32];
    sortie.copy_from_slice(&digest_externe);
    sortie
}

fn egalite_constante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        difference |= x ^ y;
    }
    difference == 0
}

fn verifier_secret(secret: &[u8]) -> Result<(), TokenError> {
    if secret.len() < TAILLE_MINIMALE_SECRET {
        return Err(TokenError::SecretInvalide);
    }
    Ok(())
}

fn signer(secret: &[u8], payload: &Value) -> String {
    let entete = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let charge = URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
    let a_signer = format!("{entete}.{charge}");
    let signature = hmac_sha256(secret, a_signer.as_bytes());
    format!("{a_signer}.{}", URL_SAFE_NO_PAD.encode(signature))
}

fn verifier(
    secret: &[u8],
    jeton: &str,
    type_attendu: &str,
    maintenant: i64,
) -> Result<Value, TokenError> {
    verifier_secret(secret)?;
    let parties: Vec<&str> = jeton.split('.').collect();
    if parties.len() != 3 {
        return Err(TokenError::Format);
    }
    let (entete_b64, charge_b64, signature_b64) = (parties[0], parties[1], parties[2]);
    if entete_b64.is_empty() || charge_b64.is_empty() || signature_b64.is_empty() {
        return Err(TokenError::Format);
    }

    let signature = URL_SAFE_NO_PAD
        .decode(signature_b64)
        .map_err(|_| TokenError::Format)?;
    let a_signer = format!("{entete_b64}.{charge_b64}");
    let attendue = hmac_sha256(secret, a_signer.as_bytes());
    if !egalite_constante(&signature, &attendue) {
        return Err(TokenError::Signature);
    }

    let entete_bytes = URL_SAFE_NO_PAD
        .decode(entete_b64)
        .map_err(|_| TokenError::Format)?;
    let entete: Value = serde_json::from_slice(&entete_bytes).map_err(|_| TokenError::Format)?;
    if entete.get("alg").and_then(Value::as_str) != Some("HS256")
        || entete.get("typ").and_then(Value::as_str) != Some("JWT")
    {
        return Err(TokenError::Header);
    }

    let charge_bytes = URL_SAFE_NO_PAD
        .decode(charge_b64)
        .map_err(|_| TokenError::Format)?;
    let charge: Value = serde_json::from_slice(&charge_bytes).map_err(|_| TokenError::Format)?;
    if charge.get("typ").and_then(Value::as_str) != Some(type_attendu) {
        return Err(TokenError::Type);
    }

    let exp = charge
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    if exp <= maintenant {
        return Err(TokenError::Expired);
    }
    let iat = charge
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    if iat > maintenant + 60 {
        return Err(TokenError::Format);
    }

    Ok(charge)
}

fn uuid_champ(charge: &Value, cle: &str) -> Result<Uuid, TokenError> {
    charge
        .get(cle)
        .and_then(Value::as_str)
        .and_then(|valeur| Uuid::parse_str(valeur).ok())
        .ok_or(TokenError::Format)
}

fn empreinte_champ(charge: &Value) -> Result<String, TokenError> {
    charge
        .get("cred")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or(TokenError::Format)
}

/// Signe un jeton d'accès JWT HS256 pour le tenant et la session donnés.
pub fn sign_access_token(secret: &[u8], claims: &AccessClaims) -> String {
    let payload = json!({
        "typ": "access",
        "sub": claims.sub.to_string(),
        "sid": claims.sid.to_string(),
        "tenant_id": claims.tenant_id.as_uuid().to_string(),
        "ver": claims.ver,
        "jti": claims.jti.to_string(),
        "iat": claims.iat,
        "exp": claims.exp,
    });
    signer(secret, &payload)
}

/// Vérifie la signature, le type et l'expiration d'un jeton d'accès puis
/// retourne ses claims.
pub fn verify_access_token(
    secret: &[u8],
    token: &str,
    now: i64,
) -> Result<AccessClaims, TokenError> {
    let charge = verifier(secret, token, "access", now)?;
    let sub = uuid_champ(&charge, "sub")?;
    let sid = uuid_champ(&charge, "sid")?;
    let tenant_uuid = uuid_champ(&charge, "tenant_id")?;
    let ver = charge
        .get("ver")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    let jti = uuid_champ(&charge, "jti")?;
    let iat = charge
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    let exp = charge
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    Ok(AccessClaims {
        sub,
        sid,
        tenant_id: TenantId::from_uuid(tenant_uuid),
        ver,
        jti,
        iat,
        exp,
    })
}

/// Signe un ticket de sélection d'établissement à courte durée de vie.
pub fn sign_selection_ticket(secret: &[u8], claims: &SelectionClaims) -> String {
    let payload = json!({
        "typ": "tenant_selection",
        "sub": claims.sub.to_string(),
        "cred": claims.empreinte,
        "jti": claims.jti.to_string(),
        "iat": claims.iat,
        "exp": claims.exp,
    });
    signer(secret, &payload)
}

/// Vérifie la signature, le type et l'expiration d'un ticket de sélection.
pub fn verify_selection_ticket(
    secret: &[u8],
    ticket: &str,
    now: i64,
) -> Result<SelectionClaims, TokenError> {
    let charge = verifier(secret, ticket, "tenant_selection", now)?;
    let sub = uuid_champ(&charge, "sub")?;
    let jti = uuid_champ(&charge, "jti")?;
    let iat = charge
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    let exp = charge
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    Ok(SelectionClaims {
        sub,
        empreinte: empreinte_champ(&charge)?,
        jti,
        iat,
        exp,
    })
}

/// Signe un ticket de sortie (`typ = school_exit`).
pub fn sign_school_exit_ticket(secret: &[u8], claims: &SchoolExitClaims) -> String {
    let payload = json!({
        "typ": "school_exit",
        "sub": claims.sub.to_string(),
        "cred": claims.empreinte,
        "iat": claims.iat,
        "exp": claims.exp,
    });
    signer(secret, &payload)
}

/// Vérifie la signature, le type et l'expiration d'un ticket de sortie.
pub fn verify_school_exit_ticket(
    secret: &[u8],
    ticket: &str,
    now: i64,
) -> Result<SchoolExitClaims, TokenError> {
    let charge = verifier(secret, ticket, "school_exit", now)?;
    let entier = |cle| {
        charge
            .get(cle)
            .and_then(Value::as_i64)
            .ok_or(TokenError::Format)
    };
    Ok(SchoolExitClaims {
        sub: uuid_champ(&charge, "sub")?,
        empreinte: empreinte_champ(&charge)?,
        iat: entier("iat")?,
        exp: entier("exp")?,
    })
}

fn sign_mfa_ticket(secret: &[u8], type_ticket: &str, claims: &MfaTicketClaims) -> String {
    let payload = json!({
        "typ": type_ticket,
        "sub": claims.sub.to_string(),
        "cred": claims.empreinte,
        "rpl": claims.remplacement,
        "jti": claims.jti.to_string(),
        "iat": claims.iat,
        "exp": claims.exp,
    });
    signer(secret, &payload)
}

fn verify_mfa_ticket(
    secret: &[u8],
    ticket: &str,
    type_attendu: &str,
    now: i64,
) -> Result<MfaTicketClaims, TokenError> {
    let charge = verifier(secret, ticket, type_attendu, now)?;
    let sub = uuid_champ(&charge, "sub")?;
    let remplacement = match charge.get("rpl") {
        None | Some(Value::Null) => None,
        Some(_) => Some(uuid_champ(&charge, "rpl")?),
    };
    let jti = uuid_champ(&charge, "jti")?;
    let iat = charge
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    let exp = charge
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    Ok(MfaTicketClaims {
        sub,
        empreinte: empreinte_champ(&charge)?,
        remplacement,
        jti,
        iat,
        exp,
    })
}

/// Signe un ticket de défi MFA (`typ = mfa_challenge`) émis après mot de passe
/// valide lorsque le compte a le MFA actif.
pub fn sign_mfa_challenge_ticket(secret: &[u8], claims: &MfaTicketClaims) -> String {
    sign_mfa_ticket(secret, "mfa_challenge", claims)
}

/// Vérifie la signature, le type et l'expiration d'un ticket de défi MFA.
pub fn verify_mfa_challenge_ticket(
    secret: &[u8],
    ticket: &str,
    now: i64,
) -> Result<MfaTicketClaims, TokenError> {
    verify_mfa_ticket(secret, ticket, "mfa_challenge", now)
}

/// Signe un ticket d'enrôlement MFA forcé (`typ = mfa_enrollment`) émis après
/// mot de passe valide lorsqu'un rôle sensible exige le MFA et qu'il n'est pas
/// encore actif.
pub fn sign_mfa_enrollment_ticket(secret: &[u8], claims: &MfaTicketClaims) -> String {
    sign_mfa_ticket(secret, "mfa_enrollment", claims)
}

/// Vérifie la signature, le type et l'expiration d'un ticket d'enrôlement MFA.
pub fn verify_mfa_enrollment_ticket(
    secret: &[u8],
    ticket: &str,
    now: i64,
) -> Result<MfaTicketClaims, TokenError> {
    verify_mfa_ticket(secret, ticket, "mfa_enrollment", now)
}

/// Signe un jeton de step-up (`typ = step_up`) lié à une session.
pub fn sign_step_up_token(secret: &[u8], claims: &StepUpClaims) -> String {
    let payload = json!({
        "typ": "step_up",
        "sub": claims.sub.to_string(),
        "sid": claims.sid.to_string(),
        "tenant_id": claims.tenant_id.as_uuid().to_string(),
        "mfa": claims.par_code,
        "jti": claims.jti.to_string(),
        "iat": claims.iat,
        "exp": claims.exp,
    });
    signer(secret, &payload)
}

/// Vérifie la signature, le type et l'expiration d'un jeton de step-up.
pub fn verify_step_up_token(
    secret: &[u8],
    token: &str,
    now: i64,
) -> Result<StepUpClaims, TokenError> {
    let charge = verifier(secret, token, "step_up", now)?;
    let sub = uuid_champ(&charge, "sub")?;
    let sid = uuid_champ(&charge, "sid")?;
    let tenant_uuid = uuid_champ(&charge, "tenant_id")?;
    let jti = uuid_champ(&charge, "jti")?;
    let iat = charge
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    let exp = charge
        .get("exp")
        .and_then(Value::as_i64)
        .ok_or(TokenError::Format)?;
    Ok(StepUpClaims {
        sub,
        sid,
        tenant_id: TenantId::from_uuid(tenant_uuid),
        par_code: charge.get("mfa").and_then(Value::as_bool).unwrap_or(false),
        jti,
        iat,
        exp,
    })
}

/// Signe un lien de téléchargement (`typ = download`).
pub fn sign_download_token(secret: &[u8], claims: &DownloadClaims) -> String {
    let payload = json!({
        "typ": "download",
        "sub": claims.sub.to_string(),
        "sid": claims.sid.to_string(),
        "tenant_id": claims.tenant_id.as_uuid().to_string(),
        "ver": claims.ver,
        "path": claims.path,
        "iat": claims.iat,
        "exp": claims.exp,
    });
    signer(secret, &payload)
}

/// Vérifie la signature, le type et l'expiration d'un lien de téléchargement.
pub fn verify_download_token(
    secret: &[u8],
    token: &str,
    now: i64,
) -> Result<DownloadClaims, TokenError> {
    let charge = verifier(secret, token, "download", now)?;
    let nombre = |cle: &str| {
        charge
            .get(cle)
            .and_then(Value::as_i64)
            .ok_or(TokenError::Format)
    };
    Ok(DownloadClaims {
        sub: uuid_champ(&charge, "sub")?,
        sid: uuid_champ(&charge, "sid")?,
        tenant_id: TenantId::from_uuid(uuid_champ(&charge, "tenant_id")?),
        ver: nombre("ver")?,
        path: charge
            .get("path")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or(TokenError::Format)?,
        iat: nombre("iat")?,
        exp: nombre("exp")?,
    })
}

/// Génère un jeton de rafraîchissement opaque et son hachage SHA-256.
///
/// Retourne `(jeton_brut, hachage)` : le jeton brut n'est remis qu'au client,
/// seul le hachage est stocké en base (`sessions.refresh_token_hash` pour le
/// jeton courant, `session_refresh_history` pour les jetons consommés).
pub fn generate_refresh_token() -> (String, String) {
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let hash = hash_token(&secret);
    (secret, hash)
}

/// Vérifie qu'une valeur brute a le format d'un jeton de rafraîchissement
/// émis par [`generate_refresh_token`] : 64 caractères hexadécimaux
/// minuscules. Toute autre valeur est refusée avant tout accès base.
pub fn est_format_jeton_de_rafraichissement_valide(jeton: &str) -> bool {
    jeton.len() == 64
        && jeton
            .bytes()
            .all(|octet| matches!(octet, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"secret-de-test-uniquement-non-produit-0123456789";

    fn claims_acces() -> AccessClaims {
        AccessClaims {
            sub: Uuid::from_u128(1),
            sid: Uuid::from_u128(2),
            tenant_id: TenantId::from_uuid(Uuid::from_u128(3)),
            ver: 1,
            jti: Uuid::from_u128(4),
            iat: 1_800_000_000,
            exp: 1_800_000_900,
        }
    }

    fn claims_selection() -> SelectionClaims {
        SelectionClaims {
            sub: Uuid::from_u128(1),
            empreinte: "0123456789abcdef".to_string(),
            jti: Uuid::from_u128(5),
            iat: 1_800_000_000,
            exp: 1_800_000_300,
        }
    }

    #[test]
    fn hmac_sha256_conforme_au_vecteur_rfc_4231() {
        // RFC 4231, cas de test 2 : clé « Jefe », données « what do ya want
        // for nothing? ».
        let digest = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let attendu = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
        let hex: String = digest.iter().map(|octet| format!("{octet:02x}")).collect();
        assert_eq!(hex, attendu);
    }

    #[test]
    fn le_jeton_d_acces_porte_le_tenant_et_la_session() {
        let claims = claims_acces();
        let jeton = sign_access_token(SECRET, &claims);
        assert_eq!(jeton.split('.').count(), 3);
        let relu = verify_access_token(SECRET, &jeton, 1_800_000_100).expect("jeton valide");
        assert_eq!(relu, claims);
        assert_eq!(relu.tenant_id, claims.tenant_id);
    }

    #[test]
    fn le_ticket_de_selection_est_court_et_verifiable() {
        let claims = claims_selection();
        let ticket = sign_selection_ticket(SECRET, &claims);
        let relu = verify_selection_ticket(SECRET, &ticket, 1_800_000_100).expect("ticket valide");
        assert_eq!(relu, claims);
    }

    #[test]
    fn un_jeton_expire_est_refuse() {
        let claims = claims_acces();
        let jeton = sign_access_token(SECRET, &claims);
        assert_eq!(
            verify_access_token(SECRET, &jeton, claims.exp),
            Err(TokenError::Expired)
        );
        assert_eq!(
            verify_access_token(SECRET, &jeton, claims.exp + 1),
            Err(TokenError::Expired)
        );

        let ticket = sign_selection_ticket(SECRET, &claims_selection());
        assert_eq!(
            verify_selection_ticket(SECRET, &ticket, claims.exp + 2),
            Err(TokenError::Expired)
        );
    }

    #[test]
    fn une_signature_alteree_ou_un_autre_secret_sont_refuses() {
        let claims = claims_acces();
        let jeton = sign_access_token(SECRET, &claims);

        let mut parties: Vec<String> = jeton.split('.').map(str::to_string).collect();
        let premier = if parties[2].starts_with('A') {
            'B'
        } else {
            'A'
        };
        parties[2] = format!("{premier}{}", &parties[2][1..]);
        let altere = parties.join(".");
        assert!(
            matches!(
                verify_access_token(SECRET, &altere, claims.iat + 1),
                Err(TokenError::Signature) | Err(TokenError::Format)
            ),
            "signature altérée refusée"
        );

        let autre_secret = b"autre-secret-de-test-uniquement-non-produit-9876543210";
        assert_eq!(
            verify_access_token(autre_secret, &jeton, claims.iat + 1),
            Err(TokenError::Signature)
        );

        // Charge modifiée sans nouvelle signature (tenant forgé).
        let charge_forgee = URL_SAFE_NO_PAD.encode(
            json!({
                "typ": "access",
                "sub": claims.sub.to_string(),
                "sid": claims.sid.to_string(),
                "tenant_id": Uuid::from_u128(999).to_string(),
                "ver": 1,
                "jti": claims.jti.to_string(),
                "iat": claims.iat,
                "exp": claims.exp,
            })
            .to_string()
            .as_bytes(),
        );
        let entete = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let forge = format!("{entete}.{charge_forgee}.{}", parties[2]);
        assert_eq!(
            verify_access_token(SECRET, &forge, claims.iat + 1),
            Err(TokenError::Signature)
        );
    }

    #[test]
    fn les_types_de_jetons_ne_sont_pas_interchangeables() {
        let acces = sign_access_token(SECRET, &claims_acces());
        assert_eq!(
            verify_selection_ticket(SECRET, &acces, 1_800_000_100),
            Err(TokenError::Type)
        );

        let ticket = sign_selection_ticket(SECRET, &claims_selection());
        assert_eq!(
            verify_access_token(SECRET, &ticket, 1_800_000_100),
            Err(TokenError::Type)
        );
    }

    #[test]
    fn un_ticket_de_sortie_n_est_ni_un_acces_ni_un_choix_d_ecole() {
        let claims = SchoolExitClaims {
            sub: Uuid::from_u128(1),
            empreinte: "0123456789abcdef".to_string(),
            iat: 1_800_000_000,
            exp: 1_800_000_000 + SCHOOL_EXIT_TTL_SECONDS,
        };
        let ticket = sign_school_exit_ticket(SECRET, &claims);
        assert_eq!(
            verify_school_exit_ticket(SECRET, &ticket, claims.iat + 1),
            Ok(claims.clone())
        );
        assert_eq!(
            verify_school_exit_ticket(SECRET, &ticket, claims.exp),
            Err(TokenError::Expired)
        );
        assert_eq!(
            verify_access_token(SECRET, &ticket, claims.iat + 1),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_selection_ticket(SECRET, &ticket, claims.iat + 1),
            Err(TokenError::Type)
        );
        let acces = sign_access_token(SECRET, &claims_acces());
        assert_eq!(
            verify_school_exit_ticket(SECRET, &acces, claims.iat + 1),
            Err(TokenError::Type)
        );
    }

    fn claims_mfa() -> MfaTicketClaims {
        MfaTicketClaims {
            sub: Uuid::from_u128(1),
            empreinte: "0123456789abcdef".to_string(),
            remplacement: Some(Uuid::from_u128(8)),
            jti: Uuid::from_u128(6),
            iat: 1_800_000_000,
            exp: 1_800_000_300,
        }
    }

    fn claims_step_up() -> StepUpClaims {
        StepUpClaims {
            sub: Uuid::from_u128(1),
            sid: Uuid::from_u128(2),
            tenant_id: TenantId::from_uuid(Uuid::from_u128(3)),
            par_code: true,
            jti: Uuid::from_u128(7),
            iat: 1_800_000_000,
            exp: 1_800_000_300,
        }
    }

    #[test]
    fn un_jeton_qui_ne_dit_pas_comment_l_identite_est_confirmee_vaut_un_mot_de_passe() {
        let charge = json!({
            "typ": "step_up",
            "sub": Uuid::from_u128(1).to_string(),
            "sid": Uuid::from_u128(2).to_string(),
            "tenant_id": Uuid::from_u128(3).to_string(),
            "jti": Uuid::from_u128(7).to_string(),
            "iat": 1_800_000_000,
            "exp": 1_800_000_300,
        });
        let lu = verify_step_up_token(SECRET, &signer(SECRET, &charge), 1_800_000_100);
        assert_eq!(lu.map(|claims| claims.par_code), Ok(false));
    }

    #[test]
    fn un_ticket_sans_empreinte_est_refuse() {
        let ticket = |typ: &str| {
            let charge = json!({
                "typ": typ,
                "sub": Uuid::from_u128(1).to_string(),
                "jti": Uuid::from_u128(5).to_string(),
                "iat": 1_800_000_000,
                "exp": 1_800_000_300,
            });
            signer(SECRET, &charge)
        };
        assert_eq!(
            verify_selection_ticket(SECRET, &ticket("tenant_selection"), 1_800_000_100),
            Err(TokenError::Format)
        );
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &ticket("mfa_challenge"), 1_800_000_100),
            Err(TokenError::Format)
        );
        assert_eq!(
            verify_mfa_enrollment_ticket(SECRET, &ticket("mfa_enrollment"), 1_800_000_100),
            Err(TokenError::Format)
        );
    }

    #[test]
    fn les_tickets_mfa_et_step_up_sont_signes_et_verifiables() {
        let claims = claims_mfa();
        let defi = sign_mfa_challenge_ticket(SECRET, &claims);
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &defi, 1_800_000_100).expect("défi valide"),
            claims
        );
        let enrolement = sign_mfa_enrollment_ticket(SECRET, &claims);
        assert_eq!(
            verify_mfa_enrollment_ticket(SECRET, &enrolement, 1_800_000_100)
                .expect("enrôlement valide"),
            claims
        );

        let step_up_claims = claims_step_up();
        let step_up = sign_step_up_token(SECRET, &step_up_claims);
        let relu = verify_step_up_token(SECRET, &step_up, 1_800_000_100).expect("step-up valide");
        assert_eq!(relu, step_up_claims);
        assert_eq!(relu.tenant_id, step_up_claims.tenant_id);

        // Expiration et signature altérée.
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &defi, claims.exp),
            Err(TokenError::Expired)
        );
        assert_eq!(
            verify_step_up_token(SECRET, &step_up, step_up_claims.exp + 1),
            Err(TokenError::Expired)
        );
        let autre_secret = b"autre-secret-de-test-uniquement-non-produit-9876543210";
        assert_eq!(
            verify_mfa_challenge_ticket(autre_secret, &defi, 1_800_000_100),
            Err(TokenError::Signature)
        );
        assert_eq!(
            verify_step_up_token(autre_secret, &step_up, 1_800_000_100),
            Err(TokenError::Signature)
        );
    }

    #[test]
    fn les_tickets_mfa_les_jetons_d_acces_et_le_step_up_sont_cloisonnes() {
        let acces = sign_access_token(SECRET, &claims_acces());
        let selection = sign_selection_ticket(SECRET, &claims_selection());
        let defi = sign_mfa_challenge_ticket(SECRET, &claims_mfa());
        let enrolement = sign_mfa_enrollment_ticket(SECRET, &claims_mfa());
        let step_up = sign_step_up_token(SECRET, &claims_step_up());

        // Un ticket de défi n'ouvre pas une session, ni ne sert d'enrôlement
        // ou de step-up.
        assert_eq!(
            verify_access_token(SECRET, &defi, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_selection_ticket(SECRET, &defi, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_mfa_enrollment_ticket(SECRET, &defi, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_step_up_token(SECRET, &defi, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &enrolement, 1_800_000_100),
            Err(TokenError::Type)
        );
        // Un jeton d'accès, de sélection ou de step-up ne vaut pas ticket MFA.
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &acces, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &selection, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_mfa_challenge_ticket(SECRET, &step_up, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_mfa_enrollment_ticket(SECRET, &acces, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_step_up_token(SECRET, &acces, 1_800_000_100),
            Err(TokenError::Type)
        );
        assert_eq!(
            verify_step_up_token(SECRET, &defi, 1_800_000_100),
            Err(TokenError::Type)
        );
    }

    fn claims_lien() -> DownloadClaims {
        DownloadClaims {
            sub: Uuid::from_u128(1),
            sid: Uuid::from_u128(2),
            tenant_id: TenantId::from_uuid(Uuid::from_u128(3)),
            ver: 1,
            path: format!("/api/v1/report-cards/{}/pdf", Uuid::from_u128(8)),
            iat: 1_800_000_000,
            exp: 1_800_000_300,
        }
    }

    #[test]
    fn un_lien_de_telechargement_se_relit_puis_expire() {
        let claims = claims_lien();
        let lien = sign_download_token(SECRET, &claims);
        assert_eq!(
            verify_download_token(SECRET, &lien, claims.exp - 1).as_ref(),
            Ok(&claims)
        );
        assert_eq!(
            verify_download_token(SECRET, &lien, claims.exp),
            Err(TokenError::Expired)
        );
        let autre_secret = b"autre-secret-de-test-uniquement-non-produit-9876543210";
        assert_eq!(
            verify_download_token(autre_secret, &lien, claims.iat),
            Err(TokenError::Signature)
        );
    }

    #[test]
    fn un_lien_modifie_d_un_seul_caractere_est_refuse() {
        let lien = sign_download_token(SECRET, &claims_lien());
        for rang in 0..lien.len() {
            let autre = if lien[rang..].starts_with('A') {
                "B"
            } else {
                "A"
            };
            let altere = format!("{}{autre}{}", &lien[..rang], &lien[rang + 1..]);
            assert!(
                verify_download_token(SECRET, &altere, 1_800_000_100).is_err(),
                "caractère {rang}"
            );
        }
    }

    #[test]
    fn un_lien_ne_sert_qu_a_telecharger_et_rien_d_autre_n_y_sert() {
        let lien = sign_download_token(SECRET, &claims_lien());
        let refus = |erreur: Option<TokenError>| assert_eq!(erreur, Some(TokenError::Type));
        refus(verify_access_token(SECRET, &lien, 1_800_000_100).err());
        refus(verify_selection_ticket(SECRET, &lien, 1_800_000_100).err());
        refus(verify_mfa_challenge_ticket(SECRET, &lien, 1_800_000_100).err());
        refus(verify_mfa_enrollment_ticket(SECRET, &lien, 1_800_000_100).err());
        refus(verify_step_up_token(SECRET, &lien, 1_800_000_100).err());
        for autre in [
            sign_access_token(SECRET, &claims_acces()),
            sign_selection_ticket(SECRET, &claims_selection()),
            sign_mfa_challenge_ticket(SECRET, &claims_mfa()),
            sign_mfa_enrollment_ticket(SECRET, &claims_mfa()),
            sign_step_up_token(SECRET, &claims_step_up()),
        ] {
            refus(verify_download_token(SECRET, &autre, 1_800_000_100).err());
        }
    }

    #[test]
    fn un_jeton_mal_forme_ou_un_secret_court_sont_refuses() {
        assert_eq!(
            verify_access_token(SECRET, "pas-un-jwt", 1_800_000_100),
            Err(TokenError::Format)
        );
        assert_eq!(
            verify_access_token(SECRET, "a.b.c", 1_800_000_100),
            Err(TokenError::Format)
        );
        let jeton = sign_access_token(SECRET, &claims_acces());
        assert_eq!(
            verify_access_token(b"trop-court", &jeton, 1_800_000_100),
            Err(TokenError::SecretInvalide)
        );
    }

    #[test]
    fn une_emission_dans_le_futur_lointain_est_refusee() {
        let mut claims = claims_acces();
        claims.iat = 1_800_010_000;
        claims.exp = 1_800_010_900;
        let jeton = sign_access_token(SECRET, &claims);
        assert_eq!(
            verify_access_token(SECRET, &jeton, 1_800_000_100),
            Err(TokenError::Format)
        );
    }

    #[test]
    fn le_jeton_de_rafraichissement_est_opaque_et_hache() {
        let (brut, hash) = generate_refresh_token();
        assert_eq!(brut.len(), 64);
        assert!(brut.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(hash, hash_token(&brut));
        assert_eq!(hash.len(), 64);
        assert_ne!(brut, hash);

        let (autre, autre_hash) = generate_refresh_token();
        assert_ne!(brut, autre);
        assert_ne!(hash, autre_hash);
    }

    #[test]
    fn le_format_du_jeton_de_rafraichissement_est_verifie() {
        let (brut, _) = generate_refresh_token();
        assert!(est_format_jeton_de_rafraichissement_valide(&brut));
        assert!(!est_format_jeton_de_rafraichissement_valide(&brut[..63]));
        assert!(!est_format_jeton_de_rafraichissement_valide(&format!(
            "{brut}0"
        )));
        assert!(!est_format_jeton_de_rafraichissement_valide(
            &brut.to_uppercase()
        ));
        assert!(!est_format_jeton_de_rafraichissement_valide(
            "z000000000000000000000000000000000000000000000000000000000000000"
        ));
        assert!(!est_format_jeton_de_rafraichissement_valide(""));
    }
}
