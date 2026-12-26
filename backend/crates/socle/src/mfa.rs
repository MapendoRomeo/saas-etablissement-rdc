//! Endpoints d'authentification multifacteur TOTP (US-02-08, FR-AUTH-006,
//! UX-AUTH-03, UX-AUTH-04, UX-AUTH-09, architecture § 7.2 et § 7.4).
//!
//! - `GET /api/v1/auth/mfa` : état MFA du compte connecté (`mfa_enabled`,
//!   `mfa_required`, codes de secours restants).
//! - `POST /api/v1/auth/mfa/enroll` : démarre (ou redémarre) l'enrôlement —
//!   session dont l'identité vient d'être confirmée (`401 STEP_UP_REQUIRED`
//!   sinon) ou ticket d'enrôlement remis après mot de passe pour un rôle
//!   sensible sans MFA. Retourne la clé manuelle (Base32) et l'URI `otpauth://`
//!   (rendue en QR code côté client). Le secret n'est chiffré (AES-256-GCM) et
//!   stocké qu'en attente de confirmation.
//! - `POST /api/v1/auth/mfa/confirm` : exige la même identité confirmée et un
//!   code TOTP valide (fenêtre ±1 pas, anti-rejeu), active le MFA, génère 10
//!   codes de secours hachés SHA-256 et affiche les codes en clair **une seule
//!   fois**. Depuis un ticket d'enrôlement, la connexion se poursuit dans la
//!   même réponse (session scopée ou sélection d'établissement).
//! - Remplacer un second facteur actif passe par les deux mêmes routes, avec
//!   `replace: true` depuis une session où un **code** vient de confirmer
//!   l'identité, ou avec le ticket d'un lien autorisé par la plateforme
//!   ([`crate::remplacement_mfa`]). L'ancien sert jusqu'à la confirmation du
//!   nouveau, qui donne dix codes neufs et ferme les autres sessions.
//! - `POST /api/v1/auth/mfa/verify` : vérifie le second facteur d'une
//!   connexion (code TOTP ou code de secours à usage unique) contre le défi
//!   serveur à usage unique (`mfa_challenges`), puis ouvre la session ou la
//!   sélection d'établissement (même forme que `POST /api/v1/auth/login`).
//! - `POST /api/v1/auth/step-up` : réauthentification (mot de passe, code TOTP
//!   ou code de secours) pour une action sensible ; retourne un jeton de
//!   step-up court (5 minutes) lié à la session, vérifié par
//!   [`valider_jeton_step_up`]. Les codes n'y servent qu'après une connexion qui
//!   les a demandés ; d'ici là, le mot de passe fait foi.
//!
//! Les codes TOTP, codes de secours, secrets, tickets et jetons ne sont
//! jamais journalisés ; les échecs sont limités progressivement (clé hachée
//! SHA-256 dérivée de l'identifiant utilisateur, sans PII) et audités dans
//! chaque établissement actif (`iam.mfa_failed`, `iam.step_up_failed`).

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use iam::{
    MFA_ISSUER, StepUpClaims, chiffrer_secret, construire_uri_otpauth, dechiffrer_secret,
    est_format_code_totp, generer_codes_secours, generer_secret_totp, hacher_code_secours,
    hash_token, sign_step_up_token, verifier_code_totp, verify_mfa_challenge_ticket,
    verify_mfa_enrollment_ticket, verify_password_or_dummy, verify_step_up_token,
};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::types::Json as JsonSql;
use uuid::Uuid;

use crate::alertes_compte::{Alerte, alerter};
use crate::auth::{
    auditer_evenement, avec_second_facteur, charger_appartenances, charger_identifiants,
    filtrer_appartenances_actives, finaliser_connexion, preuves_inchangees,
    reponse_trop_de_tentatives,
};
use crate::email_verification::auditer_dans_tenants_actifs;
use crate::iam::{erreur_interne, masquer_email, reponse_erreur, texte_obligatoire};
use crate::observability::RequestContext;
use crate::requete::{ErreurApi, Operation};
use crate::session::{
    ContexteSession, SessionFermee, auditer_sessions_fermees, maintenant_unix, valider_bearer,
};
use crate::state::AppState;

const MESSAGE_CODE_MFA_INVALIDE: &str = "Code de vérification invalide ou expiré.";
const MESSAGE_TICKET_MFA_INVALIDE: &str = "Votre vérification a expiré. Recommencez la connexion.";
const MESSAGE_TICKET_ENROLEMENT_INVALIDE: &str =
    "Votre session d'enrôlement a expiré. Recommencez la connexion.";
const MESSAGE_MFA_DEJA_ACTIF: &str =
    "L'authentification multifacteur est déjà active sur ce compte.";
const MESSAGE_RIEN_A_REMPLACER: &str =
    "Aucun second facteur n'est actif sur ce compte : il n'y a rien à remplacer.";
const MESSAGE_MFA_INDISPONIBLE: &str =
    "Le service d'authentification multifacteur est momentanément indisponible.";
const MESSAGE_STEP_UP_REFUSE: &str = "Réauthentification refusée.";
const MESSAGE_STEP_UP_REQUIS: &str =
    "Une réauthentification récente est requise pour cette action.";
const MESSAGE_CODE_REQUIS: &str = "Confirmez votre identité avec un code de votre application ou un code de secours. Le mot de passe ne suffit pas ici.";
const MESSAGE_MFA_NON_ACTIF: &str = "L'authentification multifacteur n'est pas active sur ce compte. Confirmez avec votre mot de passe.";
const MESSAGE_MFA_PREMIERE_CONNEXION: &str = "Votre second facteur servira ici après votre prochaine connexion. Confirmez avec votre mot de passe.";
const HEADER_STEP_UP: &str = "x-step-up-token";
const LONGUEUR_MAX_ACTION_STEP_UP: usize = 64;
const METHODE_TOTP: &str = "totp";
const METHODE_CODE_SECOURS: &str = "recovery_code";
const METHODE_MOT_DE_PASSE: &str = "password";
const CONTEXTE_CONNEXION: &str = "login";
const CONTEXTE_SESSION: &str = "session";
const CONTEXTE_ENROLEMENT: &str = "enrollment";
const CONTEXTE_LIEN: &str = "platform_link";
const RAISON_REMPLACEMENT: &str = "mfa_replaced";

/// État MFA d'un compte actif (`iam_etat_mfa_utilisateur`).
pub struct EtatMfa {
    pub email: String,
    pub mfa_active: bool,
    pub mfa_requis: bool,
    /// Le second facteur a servi à une connexion depuis son activation.
    pub mfa_eprouve: bool,
    pub codes_secours_restants: i32,
}

/// Clé de limitation des tentatives MFA / step-up : hachage SHA-256 d'un
/// identifiant de domaine et de l'utilisateur (jamais d'e-mail ni de code).
fn cle_throttle_mfa(user_id: Uuid) -> String {
    hash_token(&format!("mfa:{user_id}"))
}

fn reponse_ticket_mfa_invalide(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNAUTHORIZED,
        "MFA_TICKET_INVALID",
        MESSAGE_TICKET_MFA_INVALIDE,
        vec![],
    )
}

pub(crate) fn reponse_ticket_enrolement_invalide(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNAUTHORIZED,
        "MFA_ENROLLMENT_TICKET_INVALID",
        MESSAGE_TICKET_ENROLEMENT_INVALIDE,
        vec![],
    )
}

/// Refus `401 STEP_UP_REQUIRED` renvoyé aux endpoints sensibles lorsqu'aucun
/// jeton de step-up valide n'accompagne la requête.
fn reponse_step_up_requis(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
        MESSAGE_STEP_UP_REQUIS,
        vec![],
    )
}

fn cle_mfa_presente<'a>(
    state: &'a AppState,
    context: &RequestContext,
) -> Result<&'a [u8; 32], Response> {
    match state.auth.mfa_key() {
        Some(cle) => Ok(cle),
        None => {
            tracing::error!(
                request_id = %context.request_id,
                "iam_mfa_key_missing"
            );
            Err(reponse_erreur(
                context,
                StatusCode::SERVICE_UNAVAILABLE,
                "MFA_UNAVAILABLE",
                MESSAGE_MFA_INDISPONIBLE,
                vec![],
            ))
        }
    }
}

/// Charge l'état MFA d'un utilisateur (`None` si le compte est inconnu ou
/// inactif).
pub async fn charger_etat_mfa(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
) -> Result<Option<EtatMfa>, Response> {
    type LigneEtat = (String, bool, bool, bool, i32);
    let ligne: Option<LigneEtat> = sqlx::query_as(
        "SELECT email, mfa_active, mfa_requis, mfa_eprouve, codes_secours_restants
         FROM iam_etat_mfa_utilisateur($1)",
    )
    .bind(user_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|err| erreur_interne(context, &err))?;
    Ok(ligne.map(
        |(email, mfa_active, mfa_requis, mfa_eprouve, codes_secours_restants)| EtatMfa {
            email,
            mfa_active,
            mfa_requis,
            mfa_eprouve,
            codes_secours_restants,
        },
    ))
}

/// Ligne `iam_charger_mfa_utilisateur` : `(secret_chiffre, actif,
/// dernier_step, codes_restants)`.
type IdentifiantsMfa = (String, bool, Option<i64>, i32);

async fn charger_identifiants_mfa(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
) -> Result<Option<IdentifiantsMfa>, Response> {
    sqlx::query_as(
        "SELECT secret_chiffre, actif, dernier_step, codes_restants
         FROM iam_charger_mfa_utilisateur($1)",
    )
    .bind(user_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|err| erreur_interne(context, &err))
}

async fn lire_verrou(
    state: &AppState,
    context: &RequestContext,
    cle_throttle: &str,
) -> Result<i32, Response> {
    sqlx::query_scalar("SELECT iam_secondes_verrou_connexion($1)")
        .bind(cle_throttle)
        .fetch_one(state.pool())
        .await
        .map_err(|err| erreur_interne(context, &err))
}

async fn enregistrer_echec_et_lire_verrou(
    state: &AppState,
    context: &RequestContext,
    cle_throttle: &str,
) -> Result<i32, Response> {
    sqlx::query_scalar("SELECT verrou_secondes FROM iam_enregistrer_echec_connexion($1)")
        .bind(cle_throttle)
        .fetch_one(state.pool())
        .await
        .map_err(|err| erreur_interne(context, &err))
}

async fn reinitialiser_throttle(
    state: &AppState,
    context: &RequestContext,
    cle_throttle: &str,
) -> Result<(), Response> {
    sqlx::query("SELECT iam_reinitialiser_throttle_connexion($1)")
        .bind(cle_throttle)
        .execute(state.pool())
        .await
        .map_err(|err| erreur_interne(context, &err))?;
    Ok(())
}

/// Comptes dont un second facteur est en cours de vérification.
static VERIFICATIONS: Mutex<BTreeSet<Uuid>> = Mutex::new(BTreeSet::new());

fn verifications() -> MutexGuard<'static, BTreeSet<Uuid>> {
    VERIFICATIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Une vérification à la fois par compte : envoyés ensemble, des codes ou des mots de
/// passe seraient sinon tous jugés avant que le premier échec ne compte.
pub(crate) struct Verification(Uuid);

impl Verification {
    pub(crate) fn commencer(user_id: Uuid) -> Option<Self> {
        verifications().insert(user_id).then(|| Self(user_id))
    }
}

impl Drop for Verification {
    fn drop(&mut self) {
        verifications().remove(&self.0);
    }
}

/// Audite un échec MFA dans chaque établissement actif de l'utilisateur.
async fn auditer_echec_mfa(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    email: &str,
    methode: &'static str,
    contexte_mfa: &'static str,
    raison: &'static str,
) -> Result<(), Response> {
    let memberships = charger_appartenances(state, user_id)
        .await
        .map_err(|err| erreur_interne(context, &err))?;
    let metadata = json!({
        "user_id": user_id,
        "email_masked": masquer_email(email),
        "method": methode,
        "context": contexte_mfa,
        "reason": raison,
    });
    auditer_dans_tenants_actifs(
        state,
        context,
        user_id,
        &memberships,
        crate::audit_matrice::ACTION_MFA_FAILED,
        &metadata,
    )
    .await
    .map_err(|err| erreur_interne(context, &err))?;
    Ok(())
}

/// Enregistre un échec de vérification MFA, l'audite puis répond : `429
/// TOO_MANY_ATTEMPTS` avec `Retry-After` si le verrouillage progressif est
/// déclenché, sinon l'erreur générique fournie.
#[allow(clippy::too_many_arguments)]
async fn refuser_code_mfa(
    state: &AppState,
    context: &RequestContext,
    cle_throttle: &str,
    user_id: Uuid,
    email: &str,
    methode: &'static str,
    contexte_mfa: &'static str,
    raison: &'static str,
    status: StatusCode,
    code: &'static str,
    message: &'static str,
) -> Response {
    let secondes = match enregistrer_echec_et_lire_verrou(state, context, cle_throttle).await {
        Ok(secondes) => secondes,
        Err(reponse) => return reponse,
    };
    if let Err(reponse) = auditer_echec_mfa(
        state,
        context,
        user_id,
        email,
        methode,
        contexte_mfa,
        raison,
    )
    .await
    {
        return reponse;
    }
    if secondes > 0 {
        return reponse_trop_de_tentatives(context, secondes);
    }
    reponse_erreur(context, status, code, message, vec![])
}

/// Ce qui autorise à remplacer un second facteur déjà actif.
#[derive(Clone, Copy)]
enum Remplacement {
    /// Session où un code vient de confirmer l'identité.
    Session(Uuid),
    /// Lien autorisé par la plateforme, ouvert avec le mot de passe.
    Lien(Uuid),
}

impl Remplacement {
    /// `(p_session_id, p_remplacement_id)` des fonctions de la migration 0063.
    fn en_sql(self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Self::Session(id) => (Some(id), None),
            Self::Lien(id) => (None, Some(id)),
        }
    }
}

/// Identité résolue pour l'enrôlement / la confirmation : session dont l'identité
/// vient d'être confirmée (`origine = "session"`), ticket d'enrôlement remis après
/// mot de passe (`origine = "login"`) ou après un lien de la plateforme
/// (`origine = "platform_link"`).
struct IdentiteEnrolement {
    user_id: Uuid,
    email: String,
    origine: &'static str,
    /// Connexion à poursuivre : empreinte du mot de passe portée par le ticket.
    connexion: Option<String>,
    /// Absent d'une première activation.
    remplacement: Option<Remplacement>,
}

#[derive(PartialEq)]
enum Etape {
    Preparation,
    Confirmation,
}

async fn resoudre_identite_enrolement(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    payload: &Value,
    etape: Etape,
) -> Result<IdentiteEnrolement, Response> {
    let entete_auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|valeur| valeur.to_str().ok())
        .unwrap_or("");
    if !entete_auth.trim().is_empty() {
        let session = valider_bearer(state, context, headers).await?;
        let remplace = payload.get("replace").and_then(Value::as_bool) == Some(true);
        if !remplace {
            // Un second facteur engage le compte bien après cette session.
            valider_jeton_step_up(state, context, headers, &session)?;
        } else if etape == Etape::Preparation {
            // La confirmation ne redemande rien : le secret en attente n'a été remis
            // qu'à cette session, après un code. En exiger un second priverait de son
            // dernier code de secours une personne qui a perdu son téléphone.
            exiger_code(state, context, headers, &session)?;
        }
        return Ok(IdentiteEnrolement {
            user_id: session.user_id,
            email: session.email,
            origine: CONTEXTE_SESSION,
            connexion: None,
            remplacement: remplace.then_some(Remplacement::Session(session.session_id)),
        });
    }

    let ticket = match texte_obligatoire(payload, "enrollment_ticket") {
        Some(valeur) if !valeur.trim().is_empty() => valeur.trim().to_string(),
        _ => {
            return Err(reponse_erreur(
                context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                "Les données d'enrôlement MFA sont invalides.",
                vec![
                    "enrollment_ticket : Une session authentifiée ou un ticket d'enrôlement \
                     est obligatoire."
                        .to_string(),
                ],
            ));
        }
    };
    let claims = match verify_mfa_enrollment_ticket(state.auth.secret(), &ticket, maintenant_unix())
    {
        Ok(claims) => claims,
        Err(_) => return Err(reponse_ticket_enrolement_invalide(context)),
    };
    let inchangees = preuves_inchangees(state.pool(), claims.sub, &claims.empreinte)
        .await
        .map_err(|err| erreur_interne(context, &err))?;
    if !inchangees {
        return Err(reponse_ticket_enrolement_invalide(context));
    }
    let etat = match charger_etat_mfa(state, context, claims.sub).await {
        Ok(Some(etat)) => etat,
        Ok(None) => return Err(reponse_ticket_enrolement_invalide(context)),
        Err(reponse) => return Err(reponse),
    };
    Ok(IdentiteEnrolement {
        user_id: claims.sub,
        email: etat.email,
        origine: if claims.remplacement.is_some() {
            CONTEXTE_LIEN
        } else {
            CONTEXTE_CONNEXION
        },
        connexion: Some(claims.empreinte),
        remplacement: claims.remplacement.map(Remplacement::Lien),
    })
}

/// `GET /api/v1/auth/mfa` — état MFA du compte connecté.
pub async fn etat_mfa(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let etat = match charger_etat_mfa(&state, &context, session.user_id).await {
        Ok(Some(etat)) => etat,
        Ok(None) => {
            return reponse_erreur(
                &context,
                StatusCode::UNAUTHORIZED,
                "SESSION_INVALID",
                "Votre session n'est pas valide. Connectez-vous à nouveau.",
                vec![],
            );
        }
        Err(reponse) => return reponse,
    };
    (
        StatusCode::OK,
        Json(json!({
            "mfa_enabled": etat.mfa_active,
            "mfa_required": etat.mfa_requis,
            "recovery_codes_remaining": etat.codes_secours_restants,
        })),
    )
        .into_response()
}

/// `POST /api/v1/auth/mfa/enroll` — démarre l'enrôlement TOTP : clé manuelle
/// Base32 et URI `otpauth://` (QR code côté client). Le secret n'est activé
/// qu'après confirmation par un code valide ; d'ici là, un second facteur que l'on
/// remplace reste en service.
pub async fn demarrer_enrolement(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let identite = match resoudre_identite_enrolement(
        &state,
        &context,
        &headers,
        &payload,
        Etape::Preparation,
    )
    .await
    {
        Ok(identite) => identite,
        Err(reponse) => return reponse,
    };
    let etat = match charger_etat_mfa(&state, &context, identite.user_id).await {
        Ok(Some(etat)) => etat,
        Ok(None) => return reponse_ticket_enrolement_invalide(&context),
        Err(reponse) => return reponse,
    };
    if etat.mfa_active != identite.remplacement.is_some() {
        let (code, message) = if etat.mfa_active {
            ("MFA_ALREADY_ENABLED", MESSAGE_MFA_DEJA_ACTIF)
        } else {
            ("MFA_NOT_ENABLED", MESSAGE_RIEN_A_REMPLACER)
        };
        return reponse_erreur(&context, StatusCode::CONFLICT, code, message, vec![]);
    }

    let cle = match cle_mfa_presente(&state, &context) {
        Ok(cle) => cle,
        Err(reponse) => return reponse,
    };
    let secret = generer_secret_totp();
    let secret_chiffre = match chiffrer_secret(cle, &secret) {
        Ok(chiffre) => chiffre,
        Err(err) => return erreur_interne(&context, &err),
    };
    let preparation: Result<bool, sqlx::Error> = match identite.remplacement {
        None => {
            sqlx::query_scalar("SELECT iam_preparer_enrolement_mfa($1, $2)")
                .bind(identite.user_id)
                .bind(&secret_chiffre)
                .fetch_one(state.pool())
                .await
        }
        Some(remplacement) => {
            let (session, lien) = remplacement.en_sql();
            sqlx::query_scalar("SELECT iam_preparer_remplacement_mfa($1, $2, $3, $4)")
                .bind(identite.user_id)
                .bind(session)
                .bind(lien)
                .bind(&secret_chiffre)
                .fetch_one(state.pool())
                .await
        }
    };
    let prepare = match preparation {
        Ok(prepare) => prepare,
        Err(err) => return erreur_interne(&context, &err),
    };
    if !prepare && identite.remplacement.is_some() {
        // Le lien a été annulé, ou la session fermée, depuis sa dernière lecture.
        return reponse_ticket_enrolement_invalide(&context);
    }
    if !prepare {
        return reponse_erreur(
            &context,
            StatusCode::CONFLICT,
            "MFA_ALREADY_ENABLED",
            MESSAGE_MFA_DEJA_ACTIF,
            vec![],
        );
    }

    let memberships = match charger_appartenances(&state, identite.user_id).await {
        Ok(memberships) => memberships,
        Err(err) => return erreur_interne(&context, &err),
    };
    let metadata = json!({
        "user_id": identite.user_id,
        "email_masked": masquer_email(&identite.email),
        "context": identite.origine,
        "replacement": identite.remplacement.is_some(),
    });
    if let Err(err) = auditer_dans_tenants_actifs(
        &state,
        &context,
        identite.user_id,
        &memberships,
        crate::audit_matrice::ACTION_MFA_ENROLLMENT_STARTED,
        &metadata,
    )
    .await
    {
        tracing::error!(
            request_id = %context.request_id,
            error = %err,
            "iam_mfa_enrollment_audit_failed"
        );
    }

    let otpauth_uri = construire_uri_otpauth(MFA_ISSUER, &identite.email, &secret);
    tracing::info!(
        request_id = %context.request_id,
        user_id = %identite.user_id,
        context = identite.origine,
        "iam_mfa_enrollment_started"
    );
    (
        StatusCode::OK,
        Json(json!({
            "manual_key": secret,
            "otpauth_uri": otpauth_uri,
            "issuer": MFA_ISSUER,
            "account_name": identite.email,
        })),
    )
        .into_response()
}

/// `POST /api/v1/auth/mfa/confirm` — confirme l'enrôlement avec un code TOTP
/// valide, active le MFA et renvoie les codes de secours en clair une seule
/// fois. Depuis un ticket d'enrôlement, la connexion se poursuit dans la
/// réponse (session scopée ou sélection d'établissement). Un remplacement rend
/// inutilisables l'ancien second facteur et ses codes, et ferme les autres
/// sessions du compte.
pub async fn confirmer_enrolement(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let identite = match resoudre_identite_enrolement(
        &state,
        &context,
        &headers,
        &payload,
        Etape::Confirmation,
    )
    .await
    {
        Ok(identite) => identite,
        Err(reponse) => return reponse,
    };
    let code = match texte_obligatoire(&payload, "code") {
        Some(valeur) if !valeur.trim().is_empty() => valeur.trim().to_string(),
        _ => {
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                "Le code de vérification est invalide.",
                vec!["code : Le code à 6 chiffres est obligatoire.".to_string()],
            );
        }
    };

    let cle_throttle = cle_throttle_mfa(identite.user_id);
    let secondes = match lire_verrou(&state, &context, &cle_throttle).await {
        Ok(secondes) => secondes,
        Err(reponse) => return reponse,
    };
    if secondes > 0 {
        if let Err(reponse) = auditer_echec_mfa(
            &state,
            &context,
            identite.user_id,
            &identite.email,
            METHODE_TOTP,
            identite.origine,
            "rate_limited",
        )
        .await
        {
            return reponse;
        }
        return reponse_trop_de_tentatives(&context, secondes);
    }

    let en_attente: Option<(String, bool)> = match identite.remplacement {
        None => match charger_identifiants_mfa(&state, &context, identite.user_id).await {
            Ok(identifiants) => identifiants.map(|(secret, actif, _, _)| (secret, actif)),
            Err(reponse) => return reponse,
        },
        Some(remplacement) => {
            let (session, lien) = remplacement.en_sql();
            let secret: Result<Option<String>, sqlx::Error> =
                sqlx::query_scalar("SELECT iam_secret_remplacement_mfa($1, $2, $3)")
                    .bind(identite.user_id)
                    .bind(session)
                    .bind(lien)
                    .fetch_one(state.pool())
                    .await;
            match secret {
                Ok(secret) => secret.map(|secret| (secret, false)),
                Err(err) => return erreur_interne(&context, &err),
            }
        }
    };
    let Some((secret_chiffre, actif)) = en_attente else {
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "MFA_ENROLLMENT_NOT_FOUND",
            "Aucun enrôlement MFA n'est en cours. Recommencez la configuration.",
            vec![],
        );
    };
    if actif {
        return reponse_erreur(
            &context,
            StatusCode::CONFLICT,
            "MFA_ALREADY_ENABLED",
            MESSAGE_MFA_DEJA_ACTIF,
            vec![],
        );
    }

    let step = if !est_format_code_totp(&code) {
        Err("invalid_code")
    } else {
        let cle = match cle_mfa_presente(&state, &context) {
            Ok(cle) => cle,
            Err(reponse) => return reponse,
        };
        match dechiffrer_secret(cle, &secret_chiffre) {
            Err(err) => return erreur_interne(&context, &err),
            Ok(secret) => match verifier_code_totp(&secret, &code, maintenant_unix()) {
                Some(step) => Ok(step),
                None => Err("invalid_code"),
            },
        }
    };
    let step = match step {
        Ok(step) => step,
        Err(raison) => {
            return refuser_code_mfa(
                &state,
                &context,
                &cle_throttle,
                identite.user_id,
                &identite.email,
                METHODE_TOTP,
                CONTEXTE_ENROLEMENT,
                raison,
                StatusCode::UNAUTHORIZED,
                "MFA_CODE_INVALID",
                MESSAGE_CODE_MFA_INVALIDE,
            )
            .await;
        }
    };

    let (codes_secours, hashes) = match nouveaux_codes_secours(&context) {
        Ok(codes) => codes,
        Err(reponse) => return reponse,
    };
    // Les sessions que ferme un remplacement ; `None` si rien n'a été activé.
    let activation: Result<Option<Vec<SessionFermee>>, sqlx::Error> = match identite.remplacement {
        None => sqlx::query_scalar("SELECT iam_confirmer_enrolement_mfa($1, $2, $3)")
            .bind(identite.user_id)
            .bind(step)
            .bind(&hashes)
            .fetch_one(state.pool())
            .await
            .map(|confirme: bool| confirme.then(Vec::new)),
        Some(remplacement) => {
            let (session, lien) = remplacement.en_sql();
            sqlx::query_scalar("SELECT iam_confirmer_remplacement_mfa($1, $2, $3, $4, $5, $6)")
                .bind(identite.user_id)
                .bind(session)
                .bind(lien)
                .bind(&secret_chiffre)
                .bind(step)
                .bind(&hashes)
                .fetch_one(state.pool())
                .await
                .map(|fermees: Option<JsonSql<Vec<SessionFermee>>>| fermees.map(|liste| liste.0))
        }
    };
    let activation = match activation {
        Ok(activation) => activation,
        Err(err) => return erreur_interne(&context, &err),
    };
    let Some(fermees) = activation else {
        return reponse_erreur(
            &context,
            StatusCode::CONFLICT,
            "MFA_ENROLLMENT_FAILED",
            "La confirmation de l'authentification multifacteur a échoué. Réessayez.",
            vec![],
        );
    };

    if let Err(reponse) = reinitialiser_throttle(&state, &context, &cle_throttle).await {
        return reponse;
    }
    // Audit après activation : si l'audit échoue, les codes de secours sont
    // tout de même remis (ils ne sont affichés qu'une fois).
    let memberships = match charger_appartenances(&state, identite.user_id).await {
        Ok(memberships) => memberships,
        Err(err) => {
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_mfa_enabled_audit_failed"
            );
            Vec::new()
        }
    };
    let (action, alerte) = match identite.remplacement {
        None => (
            crate::audit_matrice::ACTION_MFA_ENABLED,
            Alerte::DoubleAuthentification,
        ),
        Some(_) => (
            crate::audit_matrice::ACTION_MFA_REPLACED,
            Alerte::SecondFacteurRemplace,
        ),
    };
    let metadata = json!({
        "user_id": identite.user_id,
        "email_masked": masquer_email(&identite.email),
        "method": METHODE_TOTP,
        "recovery_codes_generated": codes_secours.len(),
        "context": identite.origine,
        "sessions_revoked": fermees.len(),
    });
    if !memberships.is_empty()
        && let Err(err) = auditer_dans_tenants_actifs(
            &state,
            &context,
            identite.user_id,
            &memberships,
            action,
            &metadata,
        )
        .await
    {
        tracing::error!(
            request_id = %context.request_id,
            error = %err,
            "iam_mfa_enabled_audit_failed"
        );
    }
    auditer_sessions_fermees(
        &state,
        &context,
        identite.user_id,
        &fermees,
        RAISON_REMPLACEMENT,
    )
    .await;
    alerter(&state, &context, identite.user_id, &memberships, &alerte).await;
    tracing::info!(
        request_id = %context.request_id,
        user_id = %identite.user_id,
        context = identite.origine,
        replacement = identite.remplacement.is_some(),
        "iam_mfa_enabled"
    );

    let mut reponse = json!({
        "enabled": true,
        "recovery_codes": codes_secours,
    });
    // Le propriétaire d'une école fermée n'a pas de session à ouvrir : il reçoit ses codes
    // de secours, affichés une seule fois, puis se reconnecte.
    let peut_entrer = !filtrer_appartenances_actives(memberships).is_empty();
    if let Some(empreinte) = &identite.connexion
        && peut_entrer
    {
        match finaliser_connexion(
            &state,
            &context,
            &headers,
            identite.user_id,
            &identite.email,
            &avec_second_facteur(empreinte, &secret_chiffre),
            Some(METHODE_TOTP),
        )
        .await
        {
            Ok(payload_session) => {
                if let (Value::Object(cible), Value::Object(source)) =
                    (&mut reponse, payload_session)
                {
                    for (cle_json, valeur) in source {
                        cible.insert(cle_json, valeur);
                    }
                }
            }
            Err(reponse_erreur_finale) => return reponse_erreur_finale,
        }
    }
    (StatusCode::OK, Json(reponse)).into_response()
}

/// Dix codes de secours neufs et leurs hachages, seuls gardés en base.
pub(crate) fn nouveaux_codes_secours(
    context: &RequestContext,
) -> Result<(Vec<String>, Vec<String>), Response> {
    let codes = generer_codes_secours();
    let hashes: Vec<String> = codes
        .iter()
        .filter_map(|code| hacher_code_secours(code))
        .collect();
    if hashes.len() != codes.len() {
        return Err(erreur_interne(context, &"génération des codes de secours"));
    }
    Ok((codes, hashes))
}

/// `POST /api/v1/auth/mfa/verify` — vérifie le second facteur d'une connexion
/// (code TOTP ou code de secours) et poursuit la connexion.
pub async fn verifier_mfa(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let ticket = match texte_obligatoire(&payload, "mfa_ticket") {
        Some(valeur) if !valeur.trim().is_empty() => valeur.trim().to_string(),
        _ => {
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                "La vérification MFA est invalide.",
                vec!["mfa_ticket : Le ticket de vérification est obligatoire.".to_string()],
            );
        }
    };
    let code = texte_obligatoire(&payload, "code")
        .map(|valeur| valeur.trim().to_string())
        .filter(|valeur| !valeur.is_empty());
    let code_secours = texte_obligatoire(&payload, "recovery_code")
        .map(|valeur| valeur.trim().to_string())
        .filter(|valeur| !valeur.is_empty());
    if code.is_some() == code_secours.is_some() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "La vérification MFA est invalide.",
            vec!["code : Indiquez soit un code à 6 chiffres, soit un code de secours.".to_string()],
        );
    }
    let est_secours = code_secours.is_some();

    let claims = match verify_mfa_challenge_ticket(state.auth.secret(), &ticket, maintenant_unix())
    {
        Ok(claims) => claims,
        Err(_) => return reponse_ticket_mfa_invalide(&context),
    };
    let user_id = claims.sub;
    let Some(_verification) = Verification::commencer(user_id) else {
        return reponse_trop_de_tentatives(&context, 1);
    };
    let ticket_hash = hash_token(&ticket);
    let defi_valide: bool = match sqlx::query_scalar("SELECT iam_defi_mfa_valide($1, $2)")
        .bind(&ticket_hash)
        .bind(user_id)
        .fetch_one(state.pool())
        .await
    {
        Ok(valide) => valide,
        Err(err) => return erreur_interne(&context, &err),
    };
    if !defi_valide {
        return reponse_ticket_mfa_invalide(&context);
    }
    match preuves_inchangees(state.pool(), user_id, &claims.empreinte).await {
        Ok(true) => {}
        Ok(false) => return reponse_ticket_mfa_invalide(&context),
        Err(err) => return erreur_interne(&context, &err),
    }

    let etat = match charger_etat_mfa(&state, &context, user_id).await {
        Ok(Some(etat)) if etat.mfa_active => etat,
        Ok(_) => return reponse_ticket_mfa_invalide(&context),
        Err(reponse) => return reponse,
    };
    // Lu avant de juger le code : remplacé pendant ce temps, il n'ouvrira aucune session.
    let secret_chiffre = match charger_identifiants_mfa(&state, &context, user_id).await {
        Ok(Some((secret, true, _, _))) => secret,
        Ok(_) => return reponse_ticket_mfa_invalide(&context),
        Err(reponse) => return reponse,
    };
    let methode_tentee = if est_secours {
        METHODE_CODE_SECOURS
    } else {
        METHODE_TOTP
    };
    let cle_throttle = cle_throttle_mfa(user_id);
    let secondes = match lire_verrou(&state, &context, &cle_throttle).await {
        Ok(secondes) => secondes,
        Err(reponse) => return reponse,
    };
    if secondes > 0 {
        if let Err(reponse) = auditer_echec_mfa(
            &state,
            &context,
            user_id,
            &etat.email,
            methode_tentee,
            CONTEXTE_CONNEXION,
            "rate_limited",
        )
        .await
        {
            return reponse;
        }
        return reponse_trop_de_tentatives(&context, secondes);
    }

    let resultat: Result<&'static str, &'static str> = if let Some(saisie) = code_secours {
        match hacher_code_secours(&saisie) {
            None => Err("invalid_code"),
            Some(hash) => {
                let consomme: bool =
                    match sqlx::query_scalar("SELECT iam_consommer_code_secours($1, $2)")
                        .bind(user_id)
                        .bind(&hash)
                        .fetch_one(state.pool())
                        .await
                    {
                        Ok(consomme) => consomme,
                        Err(err) => return erreur_interne(&context, &err),
                    };
                if consomme {
                    Ok(METHODE_CODE_SECOURS)
                } else {
                    Err("invalid_code")
                }
            }
        }
    } else {
        let saisie = code.unwrap_or_default();
        if !est_format_code_totp(&saisie) {
            Err("invalid_code")
        } else {
            let cle = match cle_mfa_presente(&state, &context) {
                Ok(cle) => cle,
                Err(reponse) => return reponse,
            };
            let secret = match dechiffrer_secret(cle, &secret_chiffre) {
                Ok(secret) => secret,
                Err(err) => return erreur_interne(&context, &err),
            };
            match verifier_code_totp(&secret, &saisie, maintenant_unix()) {
                None => Err("invalid_code"),
                Some(step) => {
                    let consomme: bool =
                        match sqlx::query_scalar("SELECT iam_consommer_step_mfa($1, $2)")
                            .bind(user_id)
                            .bind(step)
                            .fetch_one(state.pool())
                            .await
                        {
                            Ok(consomme) => consomme,
                            Err(err) => return erreur_interne(&context, &err),
                        };
                    if consomme {
                        Ok(METHODE_TOTP)
                    } else {
                        Err("replay")
                    }
                }
            }
        }
    };
    let methode = match resultat {
        Ok(methode) => methode,
        Err(raison) => {
            return refuser_code_mfa(
                &state,
                &context,
                &cle_throttle,
                user_id,
                &etat.email,
                methode_tentee,
                CONTEXTE_CONNEXION,
                raison,
                StatusCode::UNAUTHORIZED,
                "MFA_CODE_INVALID",
                MESSAGE_CODE_MFA_INVALIDE,
            )
            .await;
        }
    };

    // Défi consommé une seule fois : une seconde tentative simultanée est
    // refusée même avec un code valide.
    let defi_consomme: bool = match sqlx::query_scalar("SELECT iam_consommer_defi_mfa($1, $2)")
        .bind(&ticket_hash)
        .bind(user_id)
        .fetch_one(state.pool())
        .await
    {
        Ok(consomme) => consomme,
        Err(err) => return erreur_interne(&context, &err),
    };
    if !defi_consomme {
        return reponse_ticket_mfa_invalide(&context);
    }
    if let Err(reponse) = reinitialiser_throttle(&state, &context, &cle_throttle).await {
        return reponse;
    }

    let memberships = match charger_appartenances(&state, user_id).await {
        Ok(memberships) => memberships,
        Err(err) => return erreur_interne(&context, &err),
    };
    let metadata = json!({
        "user_id": user_id,
        "email_masked": masquer_email(&etat.email),
        "method": methode,
        "context": CONTEXTE_CONNEXION,
    });
    if let Err(err) = auditer_dans_tenants_actifs(
        &state,
        &context,
        user_id,
        &memberships,
        crate::audit_matrice::ACTION_MFA_VERIFIED,
        &metadata,
    )
    .await
    {
        return erreur_interne(&context, &err);
    }
    tracing::info!(
        request_id = %context.request_id,
        user_id = %user_id,
        method = methode,
        "iam_mfa_verified"
    );

    match finaliser_connexion(
        &state,
        &context,
        &headers,
        user_id,
        &etat.email,
        &avec_second_facteur(&claims.empreinte, &secret_chiffre),
        Some(methode),
    )
    .await
    {
        Ok(payload) => (StatusCode::OK, Json(payload)).into_response(),
        Err(reponse) => reponse,
    }
}

/// `POST /api/v1/auth/step-up` — réauthentifie la session courante (mot de
/// passe, code TOTP ou code de secours) et émet un jeton de step-up court lié
/// à la session, l'établissement et l'utilisateur (UX-AUTH-09).
pub async fn step_up(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let mot_de_passe = texte_obligatoire(&payload, "password").filter(|valeur| !valeur.is_empty());
    let code = texte_obligatoire(&payload, "code")
        .map(|valeur| valeur.trim().to_string())
        .filter(|valeur| !valeur.is_empty());
    let code_secours = texte_obligatoire(&payload, "recovery_code")
        .map(|valeur| valeur.trim().to_string())
        .filter(|valeur| !valeur.is_empty());
    let nombre = usize::from(mot_de_passe.is_some())
        + usize::from(code.is_some())
        + usize::from(code_secours.is_some());
    if nombre != 1 {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "La réauthentification est invalide.",
            vec!["Indiquez un seul moyen : password, code ou recovery_code.".to_string()],
        );
    }
    let action = match texte_obligatoire(&payload, "action") {
        None => None,
        Some(valeur) => {
            let valeur = valeur.trim().to_string();
            if valeur.chars().count() > LONGUEUR_MAX_ACTION_STEP_UP {
                return reponse_erreur(
                    &context,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "VALIDATION_ERROR",
                    "La réauthentification est invalide.",
                    vec![format!(
                        "action : L'action ne doit pas dépasser {LONGUEUR_MAX_ACTION_STEP_UP} caractères."
                    )],
                );
            }
            if valeur.is_empty() {
                None
            } else {
                Some(valeur)
            }
        }
    };

    let methode: &'static str = if mot_de_passe.is_some() {
        METHODE_MOT_DE_PASSE
    } else if code.is_some() {
        METHODE_TOTP
    } else {
        METHODE_CODE_SECOURS
    };
    let Some(_verification) = Verification::commencer(session.user_id) else {
        return reponse_trop_de_tentatives(&context, 1);
    };
    let cle_throttle = cle_throttle_mfa(session.user_id);
    let secondes = match lire_verrou(&state, &context, &cle_throttle).await {
        Ok(secondes) => secondes,
        Err(reponse) => return reponse,
    };
    if secondes > 0 {
        let metadata = json!({
            "user_id": session.user_id,
            "session_id": session.session_id,
            "method": methode,
            "action": action,
            "reason": "rate_limited",
        });
        let metadata_json = match serde_json::to_string(&metadata) {
            Ok(texte) => texte,
            Err(err) => return erreur_interne(&context, &err),
        };
        if let Err(err) = auditer_evenement(
            &state,
            &context,
            session.user_id,
            session.tenant_id,
            crate::audit_matrice::ACTION_STEP_UP_FAILED,
            &metadata_json,
        )
        .await
        {
            return erreur_interne(&context, &err);
        }
        return reponse_trop_de_tentatives(&context, secondes);
    }

    if mot_de_passe.is_none() {
        // Un second facteur ne prouve l'identité qu'après une connexion, qui
        // demande aussi le mot de passe.
        let refus = match charger_etat_mfa(&state, &context, session.user_id).await {
            Err(reponse) => return reponse,
            Ok(Some(etat)) if etat.mfa_eprouve => None,
            Ok(Some(etat)) if etat.mfa_active => {
                Some(("MFA_FIRST_LOGIN_REQUIRED", MESSAGE_MFA_PREMIERE_CONNEXION))
            }
            Ok(_) => Some(("MFA_NOT_ENABLED", MESSAGE_MFA_NON_ACTIF)),
        };
        if let Some((code, message)) = refus {
            return reponse_erreur(&context, StatusCode::CONFLICT, code, message, vec![]);
        }
    }

    let resultat: Result<(), &'static str> = if let Some(mdp) = mot_de_passe {
        match charger_identifiants(&state, &session.email).await {
            Err(err) => return erreur_interne(&context, &err),
            Ok(None) => Err("invalid_password"),
            Ok(Some((user_id, statut, hash))) => {
                let valide = verify_password_or_dummy(&mdp, Some(hash.as_str()));
                if valide && user_id == session.user_id && statut == "active" {
                    Ok(())
                } else {
                    Err("invalid_password")
                }
            }
        }
    } else if let Some(saisie) = code {
        if !est_format_code_totp(&saisie) {
            Err("invalid_code")
        } else {
            match charger_identifiants_mfa(&state, &context, session.user_id).await {
                Err(reponse) => return reponse,
                Ok(None) | Ok(Some((_, false, _, _))) => Err("mfa_not_enabled"),
                Ok(Some((secret_chiffre, true, _, _))) => {
                    let cle = match cle_mfa_presente(&state, &context) {
                        Ok(cle) => cle,
                        Err(reponse) => return reponse,
                    };
                    let secret = match dechiffrer_secret(cle, &secret_chiffre) {
                        Ok(secret) => secret,
                        Err(err) => return erreur_interne(&context, &err),
                    };
                    match verifier_code_totp(&secret, &saisie, maintenant_unix()) {
                        None => Err("invalid_code"),
                        Some(step) => {
                            let consomme: bool =
                                match sqlx::query_scalar("SELECT iam_consommer_step_mfa($1, $2)")
                                    .bind(session.user_id)
                                    .bind(step)
                                    .fetch_one(state.pool())
                                    .await
                                {
                                    Ok(consomme) => consomme,
                                    Err(err) => return erreur_interne(&context, &err),
                                };
                            if consomme { Ok(()) } else { Err("replay") }
                        }
                    }
                }
            }
        }
    } else if let Some(saisie) = code_secours {
        match hacher_code_secours(&saisie) {
            None => Err("invalid_code"),
            Some(hash) => {
                let consomme: bool =
                    match sqlx::query_scalar("SELECT iam_consommer_code_secours($1, $2)")
                        .bind(session.user_id)
                        .bind(&hash)
                        .fetch_one(state.pool())
                        .await
                    {
                        Ok(consomme) => consomme,
                        Err(err) => return erreur_interne(&context, &err),
                    };
                if consomme {
                    Ok(())
                } else {
                    Err("invalid_code")
                }
            }
        }
    } else {
        Err("invalid_code")
    };

    if let Err(raison) = resultat {
        let secondes = match enregistrer_echec_et_lire_verrou(&state, &context, &cle_throttle).await
        {
            Ok(secondes) => secondes,
            Err(reponse) => return reponse,
        };
        let metadata = json!({
            "user_id": session.user_id,
            "session_id": session.session_id,
            "method": methode,
            "action": action,
            "reason": raison,
        });
        let metadata_json = match serde_json::to_string(&metadata) {
            Ok(texte) => texte,
            Err(err) => return erreur_interne(&context, &err),
        };
        if let Err(err) = auditer_evenement(
            &state,
            &context,
            session.user_id,
            session.tenant_id,
            crate::audit_matrice::ACTION_STEP_UP_FAILED,
            &metadata_json,
        )
        .await
        {
            return erreur_interne(&context, &err);
        }
        if secondes > 0 {
            return reponse_trop_de_tentatives(&context, secondes);
        }
        return reponse_erreur(
            &context,
            StatusCode::UNAUTHORIZED,
            "STEP_UP_FAILED",
            MESSAGE_STEP_UP_REFUSE,
            vec![],
        );
    }

    if let Err(reponse) = reinitialiser_throttle(&state, &context, &cle_throttle).await {
        return reponse;
    }
    let maintenant = maintenant_unix();
    let claims = StepUpClaims {
        sub: session.user_id,
        sid: session.session_id,
        tenant_id: TenantId::from_uuid(session.tenant_id),
        par_code: methode != METHODE_MOT_DE_PASSE,
        jti: Uuid::now_v7(),
        iat: maintenant,
        exp: maintenant + state.auth.step_up_ttl_seconds,
    };
    let step_up_token = sign_step_up_token(state.auth.secret(), &claims);
    let metadata = json!({
        "user_id": session.user_id,
        "session_id": session.session_id,
        "method": methode,
        "action": action,
    });
    let metadata_json = match serde_json::to_string(&metadata) {
        Ok(texte) => texte,
        Err(err) => return erreur_interne(&context, &err),
    };
    if let Err(err) = auditer_evenement(
        &state,
        &context,
        session.user_id,
        session.tenant_id,
        crate::audit_matrice::ACTION_STEP_UP_GRANTED,
        &metadata_json,
    )
    .await
    {
        return erreur_interne(&context, &err);
    }
    tracing::info!(
        request_id = %context.request_id,
        user_id = %session.user_id,
        session_id = %session.session_id,
        method = methode,
        "iam_step_up_granted"
    );
    (
        StatusCode::OK,
        Json(json!({
            "step_up_token": step_up_token,
            "expires_in": state.auth.step_up_ttl_seconds,
        })),
    )
        .into_response()
}

/// Confirmation d'identité des actions sensibles (architecture § 7.4), avec le
/// jeton de `POST /auth/step-up`. Exigée de tous, second facteur ou non : une
/// session laissée ouverte ne doit ni approuver une paie ni annuler un paiement.
pub fn exiger_confirmation(
    op: &Operation<'_>,
    etat: &AppState,
    entetes: &HeaderMap,
) -> Result<(), ErreurApi> {
    valider_jeton_step_up(etat, &op.acteur.contexte, entetes, &op.acteur.session)?;
    Ok(())
}

/// Comme [`valider_jeton_step_up`], pour ce qui touche au second facteur lui-même :
/// il faut un code de l'application ou un code de secours. Qui n'a que le mot de
/// passe ne doit pas pouvoir remplacer ce qui protège justement contre lui.
pub(crate) fn exiger_code(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    session: &ContexteSession,
) -> Result<(), Response> {
    if valider_jeton_step_up(state, context, headers, session)?.par_code {
        return Ok(());
    }
    Err(reponse_erreur(
        context,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
        MESSAGE_CODE_REQUIS,
        vec![],
    ))
}

/// Valide le jeton de step-up transmis dans l'en-tête `X-Step-Up-Token` pour
/// une action sensible de la session courante (architecture § 7.4, UX-AUTH-09).
/// Le jeton doit être signé, de type `step_up`, non expiré et lié exactement à
/// l'utilisateur, la session et l'établissement de la requête ; sinon
/// `401 STEP_UP_REQUIRED`.
///
/// Les actions métier passent par [`exiger_confirmation`].
pub fn valider_jeton_step_up(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    session: &ContexteSession,
) -> Result<StepUpClaims, Response> {
    let jeton = headers
        .get(HEADER_STEP_UP)
        .and_then(|valeur| valeur.to_str().ok())
        .map(str::trim)
        .filter(|valeur| !valeur.is_empty());
    let Some(jeton) = jeton else {
        return Err(reponse_step_up_requis(context));
    };
    let claims = match verify_step_up_token(state.auth.secret(), jeton, maintenant_unix()) {
        Ok(claims) => claims,
        Err(_) => return Err(reponse_step_up_requis(context)),
    };
    if claims.sub != session.user_id
        || claims.sid != session.session_id
        || claims.tenant_id.as_uuid() != session.tenant_id
    {
        return Err(reponse_step_up_requis(context));
    }
    Ok(claims)
}
