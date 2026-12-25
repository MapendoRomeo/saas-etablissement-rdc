//! Endpoint d'authentification — connexion e-mail + mot de passe (US-02-02,
//! FR-AUTH-001, FR-AUTH-009, UX-AUTH-01).
//!
//! `POST /api/v1/auth/login` vérifie les identifiants (Argon2id), refuse les
//! comptes désactivés et les établissements inactifs, applique une limitation
//! progressive des tentatives par adresse e-mail (clé hachée SHA-256, état
//! identique pour un compte existant ou inconnu), ne révèle jamais l'existence
//! d'un compte par ses réponses ou son temps de réponse (hachage factice) et
//! audite les connexions et les échecs (journal `audit_events` par tenant).
//!
//! À la réussite (US-02-04, FR-IAM-002, FR-AUTH-008) :
//! - une seule appartenance active : une session scopée est créée directement
//!   et la réponse porte les jetons d'accès/rafraîchissement ;
//! - plusieurs appartenances actives : la réponse ne contient aucun jeton de
//!   session mais un ticket de sélection court (`selection_ticket`, 5 min)
//!   que le client échange sur `POST /api/v1/auth/select-tenant` contre une
//!   session scopée après re-vérification d'appartenance.
//!
//! La rotation des jetons de rafraîchissement, la détection de réutilisation
//! et la révocation de masse relèvent d'US-02-05.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use iam::{
    MfaTicketClaims, SelectionClaims, empreinte_mot_de_passe, hash_token, login_throttle_key,
    normalize_email, sign_mfa_challenge_ticket, sign_mfa_enrollment_ticket, sign_selection_ticket,
    verify_password_or_dummy,
};
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use crate::alertes_compte::signaler_appareil;
use crate::iam::{erreur_interne, masquer_email, reponse_erreur, texte_obligatoire};
use crate::mail::DELAI_REPONSE;
use crate::mfa::charger_etat_mfa;
use crate::observability::RequestContext;
use crate::session::{
    ErreurSession, agent_depuis_entetes, maintenant_unix, ouvrir_session, payload_session_ouverte,
};
use crate::state::AppState;

const MESSAGE_IDENTIFIANTS_INVALIDE: &str = "Adresse e-mail ou mot de passe incorrect.";
const MESSAGE_TROP_DE_TENTATIVES: &str =
    "Trop de tentatives de connexion. Réessayez dans quelques instants.";
const LONGUEUR_MAX_MOT_DE_PASSE_CONNEXION: usize = 1024;

/// Compte global relu par `iam_credentials_utilisateur` :
/// `(user_id, statut, hachage Argon2id)`.
type Identifiants = (Uuid, String, String);

/// Appartenance active relue par `iam_appartenances_utilisateur` :
/// `(membership_id, tenant_id, nom du tenant, statut du tenant)`.
pub type AppartenanceActive = (Uuid, Uuid, String, String);

pub fn reponse_trop_de_tentatives(context: &RequestContext, secondes: i32) -> Response {
    let mut reponse = reponse_erreur(
        context,
        StatusCode::TOO_MANY_REQUESTS,
        "TOO_MANY_ATTEMPTS",
        MESSAGE_TROP_DE_TENTATIVES,
        vec![],
    );
    if let Ok(valeur) = header::HeaderValue::from_str(&secondes.max(1).to_string()) {
        reponse.headers_mut().insert(header::RETRY_AFTER, valeur);
    }
    reponse
}

pub async fn charger_identifiants(
    state: &AppState,
    email: &str,
) -> Result<Option<Identifiants>, sqlx::Error> {
    sqlx::query_as::<_, Identifiants>(
        "SELECT user_id, statut, password_hash
         FROM iam_credentials_utilisateur($1)",
    )
    .bind(email)
    .fetch_optional(state.pool())
    .await
}

pub async fn charger_appartenances(
    state: &AppState,
    user_id: Uuid,
) -> Result<Vec<AppartenanceActive>, sqlx::Error> {
    sqlx::query_as::<_, AppartenanceActive>(
        "SELECT membership_id, tenant_id, tenant_nom, statut_tenant
         FROM iam_appartenances_utilisateur($1)",
    )
    .bind(user_id)
    .fetch_all(state.pool())
    .await
}

/// `true` si le compte a encore le mot de passe dont le ticket porte l'empreinte.
/// Un ticket de connexion ne survit pas à un changement de mot de passe.
pub async fn mot_de_passe_inchange(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    empreinte: &str,
) -> Result<bool, Response> {
    let actuelle: Option<String> = sqlx::query_scalar("SELECT iam_empreinte_mot_de_passe($1)")
        .bind(user_id)
        .fetch_one(state.pool())
        .await
        .map_err(|err| erreur_interne(context, &err))?;
    Ok(actuelle.as_deref() == Some(empreinte))
}

/// Ne conserve que les appartenances dont l'établissement est actif.
pub fn filtrer_appartenances_actives(
    memberships: Vec<AppartenanceActive>,
) -> Vec<AppartenanceActive> {
    memberships
        .into_iter()
        .filter(|(_, _, _, statut_tenant)| statut_tenant == "active")
        .collect()
}

/// Projection JSON publique d'une liste d'appartenances actives.
pub fn appartenances_en_json(appartenances: &[AppartenanceActive]) -> Vec<Value> {
    appartenances
        .iter()
        .map(|(membership_id, tenant_id, tenant_nom, _)| {
            json!({
                "membership_id": membership_id,
                "tenant_id": tenant_id,
                "tenant_name": tenant_nom,
            })
        })
        .collect()
}

pub async fn auditer_evenement(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    tenant_id: Uuid,
    action: &'static str,
    metadata_json: &str,
) -> Result<(), String> {
    let metadata: Value = serde_json::from_str(metadata_json).map_err(|err| err.to_string())?;
    let mut tx = state
        .tenant_db
        .begin(
            TenantId::from_uuid(tenant_id),
            Some(UserId::from_uuid(user_id)),
        )
        .await
        .map_err(|err| err.to_string())?;
    let contexte =
        crate::journal_audit::ContexteAudit::depuis_requete(tenant_id, Some(user_id), context);
    crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte,
        crate::journal_audit::EntreeAudit {
            action,
            ressource_type: "user",
            ressource_id: Some(user_id),
            avant: None,
            apres: None,
            metadata: &metadata,
        },
    )
    .await
    .map_err(|err| err.to_string())?;
    tx.commit().await.map_err(|err| err.to_string())
}

/// Audite un échec de connexion dans chaque tenant où l'utilisateur possède
/// une appartenance active. Sans tenant attribuable (e-mail inconnu ou aucune
/// appartenance active), l'échec est journalisé en log structuré sans PII :
/// `audit_events` exige un `tenant_id` (MT-01).
async fn auditer_echec_connexion(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    memberships: &[AppartenanceActive],
    email_masked: &str,
    reason: &'static str,
) -> Result<(), String> {
    if memberships.is_empty() {
        tracing::warn!(
            request_id = %context.request_id,
            reason,
            "iam_login_failed_sans_tenant"
        );
        return Ok(());
    }
    let metadata = json!({
        "user_id": user_id,
        "email_masked": email_masked,
        "reason": reason,
    });
    let metadata_json = serde_json::to_string(&metadata).map_err(|err| err.to_string())?;
    for (_, tenant_id, _, _) in memberships {
        auditer_evenement(
            state,
            context,
            user_id,
            *tenant_id,
            crate::audit_matrice::ACTION_LOGIN_FAILED,
            &metadata_json,
        )
        .await?;
    }
    Ok(())
}

async fn auditer_succes_connexion(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    memberships: &[AppartenanceActive],
    email_masked: &str,
    mfa_methode: Option<&'static str>,
) -> Result<(), String> {
    for (membership_id, tenant_id, _, _) in memberships {
        let mut metadata = json!({
            "user_id": user_id,
            "membership_id": membership_id,
            "email_masked": email_masked,
            "method": "password",
        });
        if let Some(methode) = mfa_methode
            && let Value::Object(carte) = &mut metadata
        {
            carte.insert("mfa".to_string(), json!(methode));
        }
        let metadata_json = serde_json::to_string(&metadata).map_err(|err| err.to_string())?;
        auditer_evenement(
            state,
            context,
            user_id,
            *tenant_id,
            crate::audit_matrice::ACTION_LOGIN_SUCCEEDED,
            &metadata_json,
        )
        .await?;
    }
    Ok(())
}

/// Enregistre un échec dans le compteur progressif, l'audite puis répond :
/// `429 TOO_MANY_ATTEMPTS` avec `Retry-After` dès que le seuil est atteint,
/// sinon l'erreur métier générique fournie.
#[allow(clippy::too_many_arguments)]
async fn refuser_connexion(
    state: &AppState,
    context: &RequestContext,
    cle_throttle: &str,
    utilisateur: Option<(Uuid, &[AppartenanceActive])>,
    email_masked: &str,
    raison: &'static str,
    status: StatusCode,
    code: &'static str,
    message: &'static str,
) -> Response {
    let secondes: i32 =
        match sqlx::query_scalar("SELECT verrou_secondes FROM iam_enregistrer_echec_connexion($1)")
            .bind(cle_throttle)
            .fetch_one(state.pool())
            .await
        {
            Ok(secondes) => secondes,
            Err(err) => return erreur_interne(context, &err),
        };

    match utilisateur {
        Some((user_id, memberships)) => {
            if let Err(err) =
                auditer_echec_connexion(state, context, user_id, memberships, email_masked, raison)
                    .await
            {
                return erreur_interne(context, &err);
            }
        }
        None => {
            tracing::warn!(
                request_id = %context.request_id,
                reason = raison,
                "iam_login_failed"
            );
        }
    }

    if secondes > 0 {
        return reponse_trop_de_tentatives(context, secondes);
    }
    reponse_erreur(context, status, code, message, vec![])
}

/// `POST /api/v1/auth/login` — connecte un utilisateur par e-mail et mot de
/// passe et renvoie ses appartenances actives dans des établissements actifs.
///
/// Un refus attend le même délai que l'adresse ait un compte ou non : celui d'un
/// compte s'inscrit au journal de chaque école, et ce temps se mesurerait.
pub async fn connecter(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let debut = Instant::now();
    let reponse = tenter_connexion(state, context, headers, payload).await;
    if reponse.status() != StatusCode::OK {
        sleep_until(debut + DELAI_REPONSE).await;
    }
    reponse
}

async fn tenter_connexion(
    state: AppState,
    context: RequestContext,
    headers: HeaderMap,
    payload: Value,
) -> Response {
    let mut details = Vec::new();
    let email = match texte_obligatoire(&payload, "email") {
        Some(brut) => match normalize_email(&brut) {
            Ok(email) => Some(email),
            Err(err) => {
                details.push(format!("email : {err}"));
                None
            }
        },
        None => {
            details.push("email : L'adresse e-mail est obligatoire.".to_string());
            None
        }
    };
    let mot_de_passe = match texte_obligatoire(&payload, "password") {
        Some(valeur) if valeur.is_empty() => {
            details.push("password : Le mot de passe est obligatoire.".to_string());
            None
        }
        Some(valeur) if valeur.chars().count() > LONGUEUR_MAX_MOT_DE_PASSE_CONNEXION => {
            details.push("password : Le mot de passe est trop long.".to_string());
            None
        }
        Some(valeur) => Some(valeur),
        None => {
            details.push("password : Le mot de passe est obligatoire.".to_string());
            None
        }
    };
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les identifiants de connexion sont invalides.",
            details,
        );
    }
    let (Some(email), Some(mot_de_passe)) = (email, mot_de_passe) else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les identifiants de connexion sont invalides.",
            vec![],
        );
    };

    let cle_throttle = login_throttle_key(&email);
    let email_masked = masquer_email(&email);

    let identifiants = match charger_identifiants(&state, &email).await {
        Ok(identifiants) => identifiants,
        Err(err) => return erreur_interne(&context, &err),
    };

    // Verrouillage progressif actif : refus immédiat avant toute vérification
    // Argon2id, avec le même comportement pour un e-mail existant ou inconnu.
    let secondes_verrou: i32 = match sqlx::query_scalar("SELECT iam_secondes_verrou_connexion($1)")
        .bind(&cle_throttle)
        .fetch_one(state.pool())
        .await
    {
        Ok(secondes) => secondes,
        Err(err) => return erreur_interne(&context, &err),
    };
    if secondes_verrou > 0 {
        if let Some((user_id, _, _)) = &identifiants {
            let memberships = match charger_appartenances(&state, *user_id).await {
                Ok(memberships) => memberships,
                Err(err) => return erreur_interne(&context, &err),
            };
            if let Err(err) = auditer_echec_connexion(
                &state,
                &context,
                *user_id,
                &memberships,
                &email_masked,
                "rate_limited",
            )
            .await
            {
                return erreur_interne(&context, &err);
            }
        } else {
            tracing::warn!(
                request_id = %context.request_id,
                reason = "rate_limited",
                "iam_login_failed"
            );
        }
        return reponse_trop_de_tentatives(&context, secondes_verrou);
    }

    // Vérification Argon2id ; un hachage factice est vérifié lorsque le compte
    // est inconnu (temps de réponse équivalent, non-énumération).
    let mot_de_passe_valide = verify_password_or_dummy(
        &mot_de_passe,
        identifiants.as_ref().map(|(_, _, hash)| hash.as_str()),
    );

    let (user_id, statut, empreinte) = match identifiants.as_ref() {
        Some((user_id, statut, hache)) => {
            (*user_id, statut.as_str(), empreinte_mot_de_passe(hache))
        }
        None => {
            return refuser_connexion(
                &state,
                &context,
                &cle_throttle,
                None,
                &email_masked,
                "invalid_credentials",
                StatusCode::UNAUTHORIZED,
                "INVALID_CREDENTIALS",
                MESSAGE_IDENTIFIANTS_INVALIDE,
            )
            .await;
        }
    };

    if !mot_de_passe_valide {
        let memberships = match charger_appartenances(&state, user_id).await {
            Ok(memberships) => memberships,
            Err(err) => return erreur_interne(&context, &err),
        };
        return refuser_connexion(
            &state,
            &context,
            &cle_throttle,
            Some((user_id, &memberships)),
            &email_masked,
            "invalid_credentials",
            StatusCode::UNAUTHORIZED,
            "INVALID_CREDENTIALS",
            MESSAGE_IDENTIFIANTS_INVALIDE,
        )
        .await;
    }

    // Le mot de passe est prouvé : les statuts de compte et d'établissement
    // peuvent être signalés sans permettre d'énumération par un tiers.
    if statut != "active" {
        let memberships = match charger_appartenances(&state, user_id).await {
            Ok(memberships) => memberships,
            Err(err) => return erreur_interne(&context, &err),
        };
        return refuser_connexion(
            &state,
            &context,
            &cle_throttle,
            Some((user_id, &memberships)),
            &email_masked,
            "account_disabled",
            StatusCode::FORBIDDEN,
            "ACCOUNT_DISABLED",
            "Ce compte est désactivé. Contactez votre administrateur.",
        )
        .await;
    }

    // Appartenances vérifiées avant toute émission : le MFA (US-02-08) n'est
    // déclenché que pour un compte actif rattaché à au moins un établissement
    // actif, comme la connexion simple.
    let memberships = match charger_appartenances(&state, user_id).await {
        Ok(memberships) => memberships,
        Err(err) => return erreur_interne(&context, &err),
    };
    let actives: Vec<AppartenanceActive> = filtrer_appartenances_actives(memberships.clone());
    if actives.is_empty() {
        return refuser_sans_appartenance_active(
            &state,
            &context,
            &cle_throttle,
            user_id,
            &memberships,
            &email_masked,
        )
        .await;
    }

    let etat_mfa = match charger_etat_mfa(&state, &context, user_id).await {
        Ok(etat) => etat,
        Err(reponse) => return reponse,
    };

    // MFA actif : aucun jeton de session ni de sélection n'est émis tant que
    // le second facteur n'est pas vérifié (`POST /api/v1/auth/mfa/verify`).
    if etat_mfa.as_ref().is_some_and(|etat| etat.mfa_active) {
        let maintenant = maintenant_unix();
        let claims = MfaTicketClaims {
            sub: user_id,
            empreinte,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + state.auth.mfa_challenge_ttl_seconds,
        };
        let mfa_ticket = sign_mfa_challenge_ticket(state.auth.secret(), &claims);
        let ticket_hash = hash_token(&mfa_ticket);
        let cree: bool = match sqlx::query_scalar("SELECT iam_creer_defi_mfa($1, $2, $3)")
            .bind(&ticket_hash)
            .bind(user_id)
            .bind(state.auth.mfa_challenge_ttl_seconds as i32)
            .fetch_one(state.pool())
            .await
        {
            Ok(cree) => cree,
            Err(err) => return erreur_interne(&context, &err),
        };
        if !cree {
            return erreur_interne(&context, &"création du défi MFA refusée");
        }
        tracing::info!(
            request_id = %context.request_id,
            user_id = %user_id,
            "iam_mfa_challenge_issued"
        );
        return (
            StatusCode::OK,
            Json(json!({
                "mfa_required": true,
                "mfa_ticket": mfa_ticket,
                "mfa_expires_in": state.auth.mfa_challenge_ttl_seconds,
                "user_id": user_id,
                "email": email,
            })),
        )
            .into_response();
    }

    // Rôle sensible sans MFA actif : le MFA est obligatoire au MVP — aucun
    // jeton de session n'est émis avant l'enrôlement confirmé
    // (`POST /api/v1/auth/mfa/enroll` puis `/mfa/confirm`).
    if etat_mfa.as_ref().is_some_and(|etat| etat.mfa_requis) {
        let maintenant = maintenant_unix();
        let claims = MfaTicketClaims {
            sub: user_id,
            empreinte,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + state.auth.mfa_enrollment_ttl_seconds,
        };
        let mfa_enrollment_ticket = sign_mfa_enrollment_ticket(state.auth.secret(), &claims);
        tracing::info!(
            request_id = %context.request_id,
            user_id = %user_id,
            "iam_mfa_enrollment_required"
        );
        return (
            StatusCode::OK,
            Json(json!({
                "mfa_enrollment_required": true,
                "mfa_enrollment_ticket": mfa_enrollment_ticket,
                "mfa_enrollment_expires_in": state.auth.mfa_enrollment_ttl_seconds,
                "user_id": user_id,
                "email": email,
            })),
        )
            .into_response();
    }

    match finaliser_connexion(
        &state, &context, &headers, user_id, &email, &empreinte, None,
    )
    .await
    {
        Ok(payload) => (StatusCode::OK, Json(payload)).into_response(),
        Err(reponse) => reponse,
    }
}

/// Refuse une connexion d'un compte actif sans établissement actif :
/// `403 NO_ACTIVE_MEMBERSHIP` (aucune appartenance) ou `403 TENANT_INACTIVE`
/// (appartenances toutes dans des établissements inactifs), avec comptage de
/// l'échec et audit par tenant.
async fn refuser_sans_appartenance_active(
    state: &AppState,
    context: &RequestContext,
    cle_throttle: &str,
    user_id: Uuid,
    memberships: &[AppartenanceActive],
    email_masked: &str,
) -> Response {
    let (raison, code, message) = if memberships.is_empty() {
        (
            "no_active_membership",
            "NO_ACTIVE_MEMBERSHIP",
            "Aucun établissement actif n'est associé à ce compte.",
        )
    } else {
        (
            "tenant_inactive",
            "TENANT_INACTIVE",
            "Cet établissement n'est pas actif. Contactez votre administrateur.",
        )
    };
    refuser_connexion(
        state,
        context,
        cle_throttle,
        Some((user_id, memberships)),
        email_masked,
        raison,
        StatusCode::FORBIDDEN,
        code,
        message,
    )
    .await
}

/// Termine une connexion authentifiée (mot de passe seul ou après MFA
/// vérifié, US-02-02 / US-02-04 / US-02-08) : marque la connexion, audite
/// `iam.login_succeeded` (avec la méthode MFA le cas échéant), réinitialise la
/// limitation des tentatives, puis renvoie soit la proposition de choix
/// d'établissement (plusieurs appartenances actives, ticket de sélection
/// court), soit une session scopée avec jetons. `empreinte` est celle du mot de
/// passe donné au début de la connexion ; le ticket de sélection la porte.
///
/// Retourne `Err(response)` en cas de refus ou de panne ; `Ok(payload)` est le
/// corps JSON 200 prêt à émettre.
pub async fn finaliser_connexion(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    user_id: Uuid,
    email: &str,
    empreinte: &str,
    mfa_methode: Option<&'static str>,
) -> Result<Value, Response> {
    let email_masked = masquer_email(email);
    let cle_throttle = login_throttle_key(email);
    let memberships = charger_appartenances(state, user_id)
        .await
        .map_err(|err| erreur_interne(context, &err))?;
    let actives: Vec<AppartenanceActive> = filtrer_appartenances_actives(memberships.clone());
    if actives.is_empty() {
        return Err(refuser_sans_appartenance_active(
            state,
            context,
            &cle_throttle,
            user_id,
            &memberships,
            &email_masked,
        )
        .await);
    }

    if let Err(err) = sqlx::query("SELECT iam_marquer_connexion_utilisateur($1)")
        .bind(user_id)
        .execute(state.pool())
        .await
    {
        return Err(erreur_interne(context, &err));
    }
    if let Err(err) = auditer_succes_connexion(
        state,
        context,
        user_id,
        &actives,
        &email_masked,
        mfa_methode,
    )
    .await
    {
        return Err(erreur_interne(context, &err));
    }
    if let Err(err) = sqlx::query("SELECT iam_reinitialiser_throttle_connexion($1)")
        .bind(&cle_throttle)
        .execute(state.pool())
        .await
    {
        return Err(erreur_interne(context, &err));
    }

    // Plusieurs appartenances : aucun jeton de session n'est émis tant que
    // l'utilisateur n'a pas choisi d'établissement (UX-AUTH-02, FR-IAM-002).
    if actives.len() > 1 {
        let maintenant = maintenant_unix();
        let claims = SelectionClaims {
            sub: user_id,
            empreinte: empreinte.to_string(),
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + state.auth.selection_ttl_seconds,
        };
        let selection_ticket = sign_selection_ticket(state.auth.secret(), &claims);
        tracing::info!(
            request_id = %context.request_id,
            user_id = %user_id,
            memberships = actives.len(),
            "iam_tenant_selection_required"
        );
        return Ok(json!({
            "selection_required": true,
            "selection_ticket": selection_ticket,
            "selection_expires_in": state.auth.selection_ttl_seconds,
            "user_id": user_id,
            "email": email,
            "memberships": appartenances_en_json(&actives),
        }));
    }

    // Une seule appartenance active : ouverture directe du tenant et émission
    // de la session scopée.
    let (adresse_ip, agent) = (context.ip.clone(), agent_depuis_entetes(headers));
    let appartenance = actives[0].clone();
    let (membership_id, tenant_id, _, _) = &appartenance;
    let jetons = match ouvrir_session(
        state,
        user_id,
        *tenant_id,
        *membership_id,
        empreinte,
        adresse_ip.as_deref(),
        agent.as_deref(),
    )
    .await
    {
        Ok(Some(jetons)) => jetons,
        Ok(None) => {
            return Err(reponse_erreur(
                context,
                StatusCode::UNAUTHORIZED,
                "INVALID_CREDENTIALS",
                MESSAGE_IDENTIFIANTS_INVALIDE,
                vec![],
            ));
        }
        Err(ErreurSession::NonAutorise) => {
            return Err(reponse_erreur(
                context,
                StatusCode::FORBIDDEN,
                "TENANT_NOT_AUTHORIZED",
                "Vous n'êtes pas autorisé à accéder à cet établissement.",
                vec![],
            ));
        }
        Err(ErreurSession::Interne(err)) => return Err(erreur_interne(context, &err)),
    };

    let mut metadata = json!({
        "user_id": user_id,
        "membership_id": membership_id,
        "session_id": jetons.session_id,
        "method": "password",
        "ip_address": adresse_ip,
        "device": iam::libelle_appareil(agent.as_deref()),
    });
    if let Some(methode) = mfa_methode
        && let Value::Object(carte) = &mut metadata
    {
        carte.insert("mfa".to_string(), json!(methode));
    }
    let metadata_json =
        serde_json::to_string(&metadata).map_err(|err| erreur_interne(context, &err))?;
    auditer_evenement(
        state,
        context,
        user_id,
        *tenant_id,
        crate::audit_matrice::ACTION_SESSION_CREATED,
        &metadata_json,
    )
    .await
    .map_err(|err| erreur_interne(context, &err))?;
    signaler_appareil(
        state,
        context,
        user_id,
        *tenant_id,
        jetons.session_id,
        agent.as_deref(),
    )
    .await;

    Ok(payload_session_ouverte(
        user_id,
        email,
        &appartenance,
        &actives,
        &jetons,
    ))
}
