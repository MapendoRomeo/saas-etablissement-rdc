//! Sessions authentifiées, sélection, bascule d'établissement et
//! rafraîchissement (US-02-04, US-02-05, FR-IAM-002, FR-AUTH-008, FR-AUTH-002,
//! FR-AUTH-009, UX-AUTH-02, architecture § 7.2).
//!
//! * `POST /api/v1/auth/select-tenant` : un utilisateur multi-établissement
//!   muni de son ticket de sélection court (5 minutes) choisit un tenant ; le
//!   serveur re-vérifie l'appartenance active, crée une session scopée et
//!   émet un jeton d'accès JWT court (15 minutes) et un jeton de
//!   rafraîchissement opaque (seul son hachage SHA-256 est stocké).
//! * `POST /api/v1/auth/switch-tenant` : un utilisateur authentifié bascule
//!   vers un autre établissement autorisé ; l'ancienne session est révoquée,
//!   une nouvelle session et de nouveaux jetons sont émis pour le tenant cible.
//!   Si un second facteur est imposé et pas encore actif, il faut se reconnecter.
//! * `POST /api/v1/auth/refresh` : fait tourner le jeton de rafraîchissement
//!   (l'ancien est consommé et ne peut plus servir) et émet un nouvel accès
//!   court ; la réutilisation d'un ancien jeton révoque toute la famille
//!   (session) et est auditée (`iam.session_revoked`, raison
//!   `refresh_token_reuse`). Une session révoquée, un compte désactivé, un
//!   établissement suspendu ou une appartenance révoquée sont refusés
//!   immédiatement (`401 SESSION_INVALID` générique).
//! * `GET /api/v1/auth/session` : valide le jeton d'accès côté serveur (session
//!   active, version, compte, tenant et appartenance) et retourne le contexte
//!   courant ainsi que les établissements accessibles.
//! * `POST /api/v1/auth/logout` : révoque la session courante si le jeton est
//!   valide (idempotent, `204`).
//! * `GET /api/v1/auth/sessions`, `DELETE /api/v1/auth/sessions/{session_id}`
//!   et `POST /api/v1/auth/sessions/revoke-others` (US-02-06, FR-AUTH-003,
//!   FR-IAM-013, UX-AUTH-08) : liste les sessions actives de l'utilisateur
//!   connecté (date, appareil, agent, adresse IP, dernière activité), révoque
//!   une session ou toutes les autres. Seules les sessions de l'utilisateur
//!   authentifié sont accessibles ; la révocation prend effet immédiatement
//!   (statut `revoked`, incrément de version) et est auditée. À la création
//!   d'une session, l'adresse du visiteur ([`RequestContext::ip`]) et l'agent
//!   utilisateur normalisé sont enregistrés pour identifier l'appareil.
//!
//! Un tenant non autorisé est refusé (`403 TENANT_NOT_AUTHORIZED`) même avec
//! un identifiant UUID valide et un ticket ou une session authentique : la
//! seule source d'autorité est l'appartenance active vérifiée en base.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use iam::{
    AccessClaims, SelectionClaims, est_format_jeton_de_rafraichissement_valide,
    generate_refresh_token, hash_token, libelle_appareil, normaliser_agent, sign_access_token,
    verify_access_token, verify_selection_ticket,
};
use kernel::TenantId;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::alertes_compte::signaler_appareil;
use crate::auth::{
    AppartenanceActive, appartenances_en_json, auditer_evenement, charger_appartenances,
    ecoles_au_choix, filtrer_appartenances_actives, preuves_inchangees,
};
use crate::iam::{erreur_interne, reponse_erreur, texte_obligatoire};
use crate::mfa::charger_etat_mfa;
use crate::observability::RequestContext;
use crate::state::AppState;

const MESSAGE_SESSION_INVALIDE: &str = "Votre session n'est pas valide. Connectez-vous à nouveau.";
const MESSAGE_TICKET_INVALIDE: &str = "Votre sélection a expiré. Reconnectez-vous.";
const MESSAGE_TENANT_NON_AUTORISE: &str = "Vous n'êtes pas autorisé à accéder à cet établissement.";
const MESSAGE_RAFRAICHISSEMENT_INVALIDE: &str = "Le jeton de rafraîchissement est invalide.";
const MESSAGE_SESSION_INTROUVABLE: &str = "La session demandée est introuvable.";
const RAISON_REVOCATION_UTILISATEUR: &str = "user_revoked";
const RAISON_REVOCATION_AUTRES: &str = "user_revoked_others";

/// Ligne renvoyée par `iam_lister_sessions` : `(session_id, tenant_id,
/// tenant_nom, membership_id, creee_le, derniere_activite_le, expire_le,
/// adresse_ip, agent, est_courante)`.
type LigneSessionAppareil = (
    Uuid,
    Uuid,
    String,
    Uuid,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    bool,
);

/// Agent utilisateur normalisé de la requête.
pub fn agent_depuis_entetes(headers: &HeaderMap) -> Option<String> {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|valeur| valeur.to_str().ok());
    normaliser_agent(agent)
}

/// Ligne renvoyée par `iam_rafraichir_session` :
/// `(resultat, famille_revoquee, session_id, user_id, tenant_id, membership_id,
///   tenant_nom, email, version, refresh_expires_in)`.
type LigneRafraichissement = (
    String,
    Option<bool>,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
);

/// Contexte d'une requête authentifiée par jeton d'accès, validé côté serveur.
#[derive(Debug, Clone)]
pub struct ContexteSession {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub tenant_id: Uuid,
    pub membership_id: Uuid,
    pub tenant_name: String,
    pub email: String,
}

/// Jetons émis à la création d'une session scopée tenant.
pub struct JetonsSession {
    pub session_id: Uuid,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub refresh_expires_in: i64,
}

/// Erreur de création de session (appartenance refusée ou panne interne).
pub enum ErreurSession {
    NonAutorise,
    Interne(String),
}

impl From<sqlx::Error> for ErreurSession {
    fn from(err: sqlx::Error) -> Self {
        Self::Interne(err.to_string())
    }
}

/// Heure courante en secondes Unix.
pub fn maintenant_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duree| duree.as_secs() as i64)
        .unwrap_or(0)
}

fn reponse_session_invalide(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNAUTHORIZED,
        "SESSION_INVALID",
        MESSAGE_SESSION_INVALIDE,
        vec![],
    )
}

fn reponse_ticket_invalide(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNAUTHORIZED,
        "SELECTION_TICKET_INVALID",
        MESSAGE_TICKET_INVALIDE,
        vec![],
    )
}

fn reponse_tenant_non_autorise(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::FORBIDDEN,
        "TENANT_NOT_AUTHORIZED",
        MESSAGE_TENANT_NON_AUTORISE,
        vec![],
    )
}

/// Session qu'une fonction SQL vient de fermer avec toutes celles d'un compte.
#[derive(Deserialize)]
pub(crate) struct SessionFermee {
    session_id: Uuid,
    tenant_id: Uuid,
    membership_id: Uuid,
}

/// Inscrit chaque session fermée au journal de son école. Elles le sont déjà en
/// base : un échec du journal est signalé sans rien annuler.
pub(crate) async fn auditer_sessions_fermees(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    sessions: &[SessionFermee],
    raison: &'static str,
) {
    for session in sessions {
        tracing::info!(
            request_id = %context.request_id,
            user_id = %user_id,
            session_id = %session.session_id,
            "iam_session_revoked"
        );
        let metadata = json!({
            "user_id": user_id,
            "session_id": session.session_id,
            "membership_id": session.membership_id,
            "reason": raison,
            "via": raison,
        });
        if let Err(err) = auditer_evenement(
            state,
            context,
            user_id,
            session.tenant_id,
            crate::audit_matrice::ACTION_SESSION_REVOKED,
            &metadata.to_string(),
        )
        .await
        {
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_session_revocation_audit_failed"
            );
        }
    }
}

/// Crée une session scopée tenant si l'appartenance est active et le tenant
/// actif (contrôle doublé côté base par `iam_creer_session`), puis émet un
/// jeton d'accès JWT et un jeton de rafraîchissement opaque.
pub async fn creer_session(
    state: &AppState,
    user_id: Uuid,
    tenant_id: Uuid,
    membership_id: Uuid,
    adresse_ip: Option<&str>,
    agent: Option<&str>,
) -> Result<JetonsSession, ErreurSession> {
    let mut conn = state.pool().acquire().await?;
    inserer_session(
        state,
        &mut conn,
        user_id,
        tenant_id,
        membership_id,
        adresse_ip,
        agent,
    )
    .await
}

/// Comme [`creer_session`], au bout d'une connexion par mot de passe : `empreinte`
/// est celle du mot de passe donné, et du second facteur s'il a servi.
/// `iam_creer_session` verrouille le compte, et l'empreinte se relit sous ce verrou. Un
/// changement simultané passe donc avant, et aucune session ne s'ouvre (`None`), ou
/// après, et il la ferme avec les autres.
pub async fn ouvrir_session(
    state: &AppState,
    user_id: Uuid,
    tenant_id: Uuid,
    membership_id: Uuid,
    empreinte: &str,
    adresse_ip: Option<&str>,
    agent: Option<&str>,
) -> Result<Option<JetonsSession>, ErreurSession> {
    let mut tx = state.pool().begin().await?;
    let jetons = inserer_session(
        state,
        &mut tx,
        user_id,
        tenant_id,
        membership_id,
        adresse_ip,
        agent,
    )
    .await?;
    if !preuves_inchangees(&mut *tx, user_id, empreinte).await? {
        return Ok(None);
    }
    tx.commit().await?;
    Ok(Some(jetons))
}

/// Remplace la session `ancienne` par une autre, dans une autre école. Les deux
/// gestes tiennent dans une transaction qui verrouille d'abord le compte : un
/// changement de mot de passe au même instant a déjà fermé l'ancienne, et rien ne
/// s'ouvre (`None`), ou ferme la nouvelle.
async fn changer_d_ecole(
    state: &AppState,
    ancienne: &ContexteSession,
    tenant_id: Uuid,
    membership_id: Uuid,
    adresse_ip: Option<&str>,
    agent: Option<&str>,
) -> Result<Option<JetonsSession>, ErreurSession> {
    let mut tx = state.pool().begin().await?;
    let jetons = inserer_session(
        state,
        &mut tx,
        ancienne.user_id,
        tenant_id,
        membership_id,
        adresse_ip,
        agent,
    )
    .await?;
    let fermee: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT tenant_id, membership_id
         FROM iam_revoquer_session($1, $2, 'tenant_switch')",
    )
    .bind(ancienne.session_id)
    .bind(ancienne.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if fermee.is_none() {
        return Ok(None);
    }
    tx.commit().await?;
    Ok(Some(jetons))
}

async fn inserer_session(
    state: &AppState,
    conn: &mut PgConnection,
    user_id: Uuid,
    tenant_id: Uuid,
    membership_id: Uuid,
    adresse_ip: Option<&str>,
    agent: Option<&str>,
) -> Result<JetonsSession, ErreurSession> {
    let (refresh_token, refresh_hash) = generate_refresh_token();
    let session_id = Uuid::now_v7();
    let duree_rafraichissement = state.auth.refresh_ttl_seconds;
    let cree: bool = sqlx::query_scalar("SELECT iam_creer_session($1, $2, $3, $4, $5, $6, $7, $8)")
        .bind(session_id)
        .bind(user_id)
        .bind(tenant_id)
        .bind(membership_id)
        .bind(&refresh_hash)
        .bind(duree_rafraichissement as i32)
        .bind(adresse_ip)
        .bind(agent)
        .fetch_one(conn)
        .await?;
    if !cree {
        return Err(ErreurSession::NonAutorise);
    }

    let maintenant = maintenant_unix();
    let access_expiration = maintenant + state.auth.access_ttl_seconds;
    let claims = AccessClaims {
        sub: user_id,
        sid: session_id,
        tenant_id: TenantId::from_uuid(tenant_id),
        ver: 1,
        jti: Uuid::now_v7(),
        iat: maintenant,
        exp: access_expiration,
    };
    let access_token = sign_access_token(state.auth.secret(), &claims);

    Ok(JetonsSession {
        session_id,
        access_token,
        refresh_token,
        expires_in: state.auth.access_ttl_seconds,
        refresh_expires_in: state.auth.refresh_ttl_seconds,
    })
}

/// Valide l'en-tête `Authorization: Bearer <jeton>` côté serveur : signature,
/// type, expiration puis état de la session, du compte, du tenant et de
/// l'appartenance en base. Toute anomalie renvoie `401 SESSION_INVALID`.
/// Établissement porté par un jeton d'accès bien signé et non expiré. Ne prouve
/// pas que la session est encore ouverte : le handler la valide de toute façon.
pub fn etablissement_du_jeton(state: &AppState, headers: &HeaderMap) -> Option<Uuid> {
    let jeton = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?
        .trim();
    verify_access_token(state.auth.secret(), jeton, maintenant_unix())
        .ok()
        .map(|claims| claims.tenant_id.as_uuid())
}

pub async fn valider_bearer(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
) -> Result<ContexteSession, Response> {
    let entete = headers
        .get(header::AUTHORIZATION)
        .and_then(|valeur| valeur.to_str().ok())
        .unwrap_or("");
    let Some(jeton) = entete
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|valeur| !valeur.is_empty())
    else {
        return Err(reponse_session_invalide(context));
    };

    let claims = match verify_access_token(state.auth.secret(), jeton, maintenant_unix()) {
        Ok(claims) => claims,
        Err(_) => return Err(reponse_session_invalide(context)),
    };

    let valide: Option<(Uuid, String, String)> = match sqlx::query_as(
        "SELECT membership_id, tenant_nom, email
         FROM iam_session_valide($1, $2, $3, $4)",
    )
    .bind(claims.sid)
    .bind(claims.sub)
    .bind(claims.tenant_id.as_uuid())
    .bind(claims.ver)
    .fetch_optional(state.pool())
    .await
    {
        Ok(ligne) => ligne,
        Err(err) => return Err(erreur_interne(context, &err)),
    };

    let Some((membership_id, tenant_name, email)) = valide else {
        return Err(reponse_session_invalide(context));
    };

    Ok(ContexteSession {
        user_id: claims.sub,
        session_id: claims.sid,
        tenant_id: claims.tenant_id.as_uuid(),
        membership_id,
        tenant_name,
        email,
    })
}

/// Retourne l'appartenance active (id, nom du tenant, e-mail) si l'utilisateur
/// est autorisé dans ce tenant actif, sinon `None`.
async fn autoriser_acces_tenant(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    tenant_id: Uuid,
) -> Result<Option<(Uuid, String, String)>, Response> {
    sqlx::query_as(
        "SELECT membership_id, tenant_nom, email
         FROM iam_autoriser_acces_tenant($1, $2)",
    )
    .bind(user_id)
    .bind(tenant_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|err| erreur_interne(context, &err))
}

async fn charger_membres_actifs(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
) -> Result<Vec<AppartenanceActive>, Response> {
    let memberships = charger_appartenances(state, user_id)
        .await
        .map_err(|err| erreur_interne(context, &err))?;
    Ok(filtrer_appartenances_actives(memberships))
}

async fn auditer_session(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    tenant_id: Uuid,
    action: &'static str,
    metadata: &Value,
) -> Result<(), Response> {
    let metadata_json =
        serde_json::to_string(metadata).map_err(|err| erreur_interne(context, &err))?;
    auditer_evenement(state, context, user_id, tenant_id, action, &metadata_json)
        .await
        .map_err(|err| erreur_interne(context, &err))
}

fn appartenance_json(appartenance: &AppartenanceActive) -> Value {
    json!({
        "membership_id": appartenance.0,
        "tenant_id": appartenance.1,
        "tenant_name": appartenance.2,
    })
}

/// Construit la réponse commune d'une session ouverte (jetons inclus).
/// Le jeton de rafraîchissement brut n'est renvoyé qu'ici, au BFF qui le
/// place en cookie `HttpOnly`.
pub fn payload_session_ouverte(
    user_id: Uuid,
    email: &str,
    tenant: &AppartenanceActive,
    memberships: &[AppartenanceActive],
    jetons: &JetonsSession,
) -> Value {
    json!({
        "selection_required": false,
        "access_token": jetons.access_token,
        "refresh_token": jetons.refresh_token,
        "token_type": "Bearer",
        "expires_in": jetons.expires_in,
        "refresh_expires_in": jetons.refresh_expires_in,
        "user_id": user_id,
        "email": email,
        "tenant": appartenance_json(tenant),
        "memberships": appartenances_en_json(memberships),
    })
}

/// `POST /api/v1/auth/select-tenant` — choisit l'établissement après une
/// connexion multi-appartenance au moyen du ticket de sélection court.
pub async fn selectionner_etablissement(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let (adresse_ip, agent) = (context.ip.clone(), agent_depuis_entetes(&headers));
    let mut details = Vec::new();
    let ticket = match texte_obligatoire(&payload, "selection_ticket") {
        Some(valeur) if !valeur.trim().is_empty() => Some(valeur.trim().to_string()),
        _ => {
            details.push("selection_ticket : Le ticket de sélection est obligatoire.".to_string());
            None
        }
    };
    let tenant_id = match texte_obligatoire(&payload, "tenant_id") {
        Some(valeur) if !valeur.trim().is_empty() => match Uuid::parse_str(valeur.trim()) {
            Ok(id) => Some(id),
            Err(_) => {
                details.push("tenant_id : L'identifiant d'établissement est invalide.".to_string());
                None
            }
        },
        _ => {
            details.push("tenant_id : L'identifiant d'établissement est obligatoire.".to_string());
            None
        }
    };
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "La sélection d'établissement est invalide.",
            details,
        );
    }
    let (Some(ticket), Some(tenant_id)) = (ticket, tenant_id) else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "La sélection d'établissement est invalide.",
            vec![],
        );
    };

    let SelectionClaims {
        sub,
        empreinte,
        jti,
        ..
    } = match verify_selection_ticket(state.auth.secret(), &ticket, maintenant_unix()) {
        Ok(claims) => claims,
        Err(_) => return reponse_ticket_invalide(&context),
    };
    match preuves_inchangees(state.pool(), sub, &empreinte).await {
        Ok(true) => {}
        Ok(false) => return reponse_ticket_invalide(&context),
        Err(err) => return erreur_interne(&context, &err),
    }

    let autorisation = match autoriser_acces_tenant(&state, &context, sub, tenant_id).await {
        Ok(autorisation) => autorisation,
        Err(reponse) => return reponse,
    };
    let Some((membership_id, tenant_nom, email)) = autorisation else {
        tracing::warn!(
            request_id = %context.request_id,
            user_id = %sub,
            tenant_id = %tenant_id,
            "iam_tenant_access_denied"
        );
        return reponse_tenant_non_autorise(&context);
    };

    let jetons = match ouvrir_session(
        &state,
        sub,
        tenant_id,
        membership_id,
        &empreinte,
        adresse_ip.as_deref(),
        agent.as_deref(),
    )
    .await
    {
        Ok(Some(jetons)) => jetons,
        Ok(None) => return reponse_ticket_invalide(&context),
        Err(ErreurSession::NonAutorise) => {
            tracing::warn!(
                request_id = %context.request_id,
                user_id = %sub,
                tenant_id = %tenant_id,
                "iam_tenant_access_denied"
            );
            return reponse_tenant_non_autorise(&context);
        }
        Err(ErreurSession::Interne(err)) => return erreur_interne(&context, &err),
    };

    let memberships = match charger_membres_actifs(&state, &context, sub).await {
        Ok(memberships) => memberships,
        Err(reponse) => return reponse,
    };
    let appartenance: AppartenanceActive =
        (membership_id, tenant_id, tenant_nom, "active".to_string());

    let metadata = json!({
        "user_id": sub,
        "membership_id": membership_id,
        "session_id": jetons.session_id,
        "method": "tenant_selection",
        "selection_ticket_jti": jti,
        "ip_address": adresse_ip,
        "device": libelle_appareil(agent.as_deref()),
    });
    if let Err(reponse) = auditer_session(
        &state,
        &context,
        sub,
        tenant_id,
        crate::audit_matrice::ACTION_SESSION_CREATED,
        &metadata,
    )
    .await
    {
        return reponse;
    }
    signaler_appareil(
        &state,
        &context,
        sub,
        tenant_id,
        jetons.session_id,
        agent.as_deref(),
    )
    .await;

    (
        StatusCode::OK,
        Json(payload_session_ouverte(
            sub,
            &email,
            &appartenance,
            &memberships,
            &jetons,
        )),
    )
        .into_response()
}

/// `POST /api/v1/auth/switch-tenant` — bascule la session authentifiée vers un
/// autre établissement autorisé : l'ancienne session est révoquée et de
/// nouveaux jetons sont émis pour le tenant cible.
pub async fn basculer_etablissement(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let (adresse_ip, agent) = (context.ip.clone(), agent_depuis_entetes(&headers));
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };

    let tenant_id = match texte_obligatoire(&payload, "tenant_id") {
        Some(valeur) if !valeur.trim().is_empty() => match Uuid::parse_str(valeur.trim()) {
            Ok(id) => id,
            Err(_) => {
                return reponse_erreur(
                    &context,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "VALIDATION_ERROR",
                    "La bascule d'établissement est invalide.",
                    vec!["tenant_id : L'identifiant d'établissement est invalide.".to_string()],
                );
            }
        },
        _ => {
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                "La bascule d'établissement est invalide.",
                vec!["tenant_id : L'identifiant d'établissement est obligatoire.".to_string()],
            );
        }
    };

    if tenant_id == session.tenant_id {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Vous travaillez déjà dans cet établissement.",
            vec![],
        );
    }

    let autorisation =
        match autoriser_acces_tenant(&state, &context, session.user_id, tenant_id).await {
            Ok(autorisation) => autorisation,
            Err(reponse) => return reponse,
        };
    let Some((membership_id, tenant_nom, email)) = autorisation else {
        tracing::warn!(
            request_id = %context.request_id,
            user_id = %session.user_id,
            tenant_id = %tenant_id,
            current_tenant_id = %session.tenant_id,
            "iam_tenant_access_denied"
        );
        // Le journal d'une école ne dit pas dans quelle autre la personne travaille.
        let metadata = json!({
            "user_id": session.user_id,
            "session_id": session.session_id,
            "reason": "tenant_not_authorized",
        });
        if let Err(reponse) = auditer_session(
            &state,
            &context,
            session.user_id,
            session.tenant_id,
            crate::audit_matrice::ACTION_TENANT_SWITCH_REFUSED,
            &metadata,
        )
        .await
        {
            return reponse;
        }
        return reponse_tenant_non_autorise(&context);
    };

    // Une bascule ouvre une session neuve de trente jours, comme une connexion :
    // elle ne dispense pas du second facteur imposé. Se reconnecter l'active.
    match charger_etat_mfa(&state, &context, session.user_id).await {
        Ok(Some(etat)) if etat.mfa_active || !etat.mfa_requis => {}
        Ok(_) => return reponse_session_invalide(&context),
        Err(reponse) => return reponse,
    }

    let jetons = match changer_d_ecole(
        &state,
        &session,
        tenant_id,
        membership_id,
        adresse_ip.as_deref(),
        agent.as_deref(),
    )
    .await
    {
        Ok(Some(jetons)) => jetons,
        Ok(None) => return reponse_session_invalide(&context),
        Err(ErreurSession::NonAutorise) => return reponse_tenant_non_autorise(&context),
        Err(ErreurSession::Interne(err)) => return erreur_interne(&context, &err),
    };

    let metadata_revocation = json!({
        "user_id": session.user_id,
        "session_id": session.session_id,
        "membership_id": session.membership_id,
        "reason": "tenant_switch",
    });
    tracing::info!(
        request_id = %context.request_id,
        user_id = %session.user_id,
        session_id = %session.session_id,
        "iam_session_revoked"
    );
    if let Err(reponse) = auditer_session(
        &state,
        &context,
        session.user_id,
        session.tenant_id,
        crate::audit_matrice::ACTION_SESSION_REVOKED,
        &metadata_revocation,
    )
    .await
    {
        return reponse;
    }

    let memberships = match charger_membres_actifs(&state, &context, session.user_id).await {
        Ok(memberships) => memberships,
        Err(reponse) => return reponse,
    };
    let appartenance: AppartenanceActive =
        (membership_id, tenant_id, tenant_nom, "active".to_string());

    let metadata_creation = json!({
        "user_id": session.user_id,
        "membership_id": membership_id,
        "session_id": jetons.session_id,
        "method": "tenant_switch",
        "ip_address": adresse_ip,
        "device": libelle_appareil(agent.as_deref()),
    });
    if let Err(reponse) = auditer_session(
        &state,
        &context,
        session.user_id,
        tenant_id,
        crate::audit_matrice::ACTION_SESSION_CREATED,
        &metadata_creation,
    )
    .await
    {
        return reponse;
    }

    (
        StatusCode::OK,
        Json(payload_session_ouverte(
            session.user_id,
            &email,
            &appartenance,
            &memberships,
            &jetons,
        )),
    )
        .into_response()
}

/// `GET /api/v1/auth/session` — retourne le contexte authentifié courant après
/// vérification serveur complète du jeton d'accès.
pub async fn session_courante(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };

    let memberships = match charger_membres_actifs(&state, &context, session.user_id).await {
        Ok(memberships) => memberships,
        Err(reponse) => return reponse,
    };
    let memberships = match ecoles_au_choix(&state, session.user_id, &memberships).await {
        Ok(memberships) => memberships,
        Err(err) => return erreur_interne(&context, &err),
    };

    (
        StatusCode::OK,
        Json(json!({
            "user_id": session.user_id,
            "email": session.email,
            "tenant": {
                "membership_id": session.membership_id,
                "tenant_id": session.tenant_id,
                "tenant_name": session.tenant_name,
            },
            "memberships": memberships,
        })),
    )
        .into_response()
}

/// `POST /api/v1/auth/refresh` — consomme le jeton de rafraîchissement courant
/// et en émet un nouveau (rotation, US-02-05). La réutilisation d'un ancien
/// jeton révoque la famille et est auditée sans révéler la cause au client
/// (`401 SESSION_INVALID` générique dans tous les cas de refus).
pub async fn rafraichir_session(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
    let jeton = match texte_obligatoire(&payload, "refresh_token") {
        Some(valeur) if !valeur.trim().is_empty() => valeur.trim().to_string(),
        _ => {
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                MESSAGE_RAFRAICHISSEMENT_INVALIDE,
                vec!["refresh_token : Le jeton de rafraîchissement est obligatoire.".to_string()],
            );
        }
    };
    if !est_format_jeton_de_rafraichissement_valide(&jeton) {
        return reponse_session_invalide(&context);
    }

    let ancien_hash = hash_token(&jeton);
    let (nouveau_jeton, nouveau_hash) = generate_refresh_token();
    let ligne: LigneRafraichissement = match sqlx::query_as(
        "SELECT resultat, famille_revoquee, session_id, user_id, tenant_id, membership_id,
                tenant_nom, email, version, refresh_expires_in
         FROM iam_rafraichir_session($1, $2)",
    )
    .bind(&ancien_hash)
    .bind(&nouveau_hash)
    .fetch_one(state.pool())
    .await
    {
        Ok(ligne) => ligne,
        Err(err) => return erreur_interne(&context, &err),
    };
    let (
        resultat,
        famille_revoquee,
        session_id,
        user_id,
        tenant_id,
        membership_id,
        tenant_nom,
        email,
        version,
        refresh_expires_in,
    ) = ligne;

    match resultat.as_str() {
        "ok" => {
            let (
                Some(session_id),
                Some(user_id),
                Some(tenant_id),
                Some(membership_id),
                Some(tenant_nom),
                Some(email),
                Some(version),
                Some(refresh_expires_in),
            ) = (
                session_id,
                user_id,
                tenant_id,
                membership_id,
                tenant_nom,
                email,
                version,
                refresh_expires_in,
            )
            else {
                return erreur_interne(
                    &context,
                    &"réponse iam_rafraichir_session incomplète pour un rafraîchissement accepté",
                );
            };

            let maintenant = maintenant_unix();
            let claims = AccessClaims {
                sub: user_id,
                sid: session_id,
                tenant_id: TenantId::from_uuid(tenant_id),
                ver: version,
                jti: Uuid::now_v7(),
                iat: maintenant,
                exp: maintenant + state.auth.access_ttl_seconds,
            };
            let access_token = sign_access_token(state.auth.secret(), &claims);

            let memberships = match charger_membres_actifs(&state, &context, user_id).await {
                Ok(memberships) => memberships,
                Err(reponse) => return reponse,
            };
            let appartenance: AppartenanceActive =
                (membership_id, tenant_id, tenant_nom, "active".to_string());
            let jetons = JetonsSession {
                session_id,
                access_token,
                refresh_token: nouveau_jeton,
                expires_in: state.auth.access_ttl_seconds,
                refresh_expires_in,
            };
            tracing::info!(
                request_id = %context.request_id,
                user_id = %user_id,
                session_id = %session_id,
                "iam_session_refreshed"
            );

            (
                StatusCode::OK,
                Json(payload_session_ouverte(
                    user_id,
                    &email,
                    &appartenance,
                    &memberships,
                    &jetons,
                )),
            )
                .into_response()
        }
        "reutilisation" => {
            tracing::warn!(
                request_id = %context.request_id,
                user_id = ?user_id,
                session_id = ?session_id,
                famille_revoquee = famille_revoquee.unwrap_or(false),
                "iam_refresh_token_reuse_detected"
            );
            if famille_revoquee == Some(true)
                && let (Some(session_id), Some(user_id), Some(tenant_id), Some(membership_id)) =
                    (session_id, user_id, tenant_id, membership_id)
            {
                let metadata = json!({
                    "user_id": user_id,
                    "session_id": session_id,
                    "membership_id": membership_id,
                    "reason": "refresh_token_reuse",
                });
                let metadata_json =
                    serde_json::to_string(&metadata).unwrap_or_else(|_| "{}".to_string());
                if let Err(err) = auditer_evenement(
                    &state,
                    &context,
                    user_id,
                    tenant_id,
                    crate::audit_matrice::ACTION_SESSION_REVOKED,
                    &metadata_json,
                )
                .await
                {
                    // La famille est déjà révoquée en base : l'échec d'audit
                    // est journalisé sans rétablir le jeton refusé.
                    tracing::error!(
                        request_id = %context.request_id,
                        error = %err,
                        "iam_session_revocation_audit_failed"
                    );
                }
            }
            reponse_session_invalide(&context)
        }
        _ => reponse_session_invalide(&context),
    }
}

/// `POST /api/v1/auth/logout` — révoque la session courante lorsqu'un jeton
/// d'accès valide est présent (idempotent : `204` sans jeton ou jeton invalide).
pub async fn deconnexion(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let entete = headers
        .get(header::AUTHORIZATION)
        .and_then(|valeur| valeur.to_str().ok())
        .unwrap_or("");
    let Some(jeton) = entete
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|valeur| !valeur.is_empty())
    else {
        return StatusCode::NO_CONTENT.into_response();
    };

    let Ok(claims) = verify_access_token(state.auth.secret(), jeton, maintenant_unix()) else {
        return StatusCode::NO_CONTENT.into_response();
    };

    let revoque: Option<(Uuid, Uuid)> = match sqlx::query_as(
        "SELECT tenant_id, membership_id
         FROM iam_revoquer_session($1, $2, 'logout')",
    )
    .bind(claims.sid)
    .bind(claims.sub)
    .fetch_optional(state.pool())
    .await
    {
        Ok(ligne) => ligne,
        Err(err) => return erreur_interne(&context, &err),
    };

    if let Some((tenant_id, membership_id)) = revoque {
        tracing::info!(
            request_id = %context.request_id,
            user_id = %claims.sub,
            session_id = %claims.sid,
            "iam_session_revoked"
        );
        let metadata = json!({
            "user_id": claims.sub,
            "session_id": claims.sid,
            "membership_id": membership_id,
            "reason": "logout",
        });
        let metadata_json = serde_json::to_string(&metadata).unwrap_or_else(|_| "{}".to_string());
        if let Err(err) = auditer_evenement(
            &state,
            &context,
            claims.sub,
            tenant_id,
            crate::audit_matrice::ACTION_SESSION_REVOKED,
            &metadata_json,
        )
        .await
        {
            // La session est déjà révoquée en base : l'échec d'audit est
            // journalisé sans empêcher la déconnexion côté client.
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_session_revocation_audit_failed"
            );
        }
    }

    StatusCode::NO_CONTENT.into_response()
}

/// `GET /api/v1/auth/sessions` — liste les sessions actives de l'utilisateur
/// connecté (tous établissements confondus, filtrées en base par
/// `p_user_id`), avec l'indication de la session courante.
pub async fn lister_sessions(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };

    let lignes: Vec<LigneSessionAppareil> = match sqlx::query_as(
        "SELECT session_id, tenant_id, tenant_nom, membership_id, creee_le,
                derniere_activite_le, expire_le, adresse_ip, agent, est_courante
         FROM iam_lister_sessions($1, $2)",
    )
    .bind(session.user_id)
    .bind(session.session_id)
    .fetch_all(state.pool())
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => return erreur_interne(&context, &err),
    };

    let sessions: Vec<Value> = lignes
        .into_iter()
        .map(
            |(
                session_id,
                tenant_id,
                tenant_nom,
                membership_id,
                creee_le,
                derniere_activite_le,
                expire_le,
                adresse_ip,
                agent,
                est_courante,
            )| {
                json!({
                    "id": session_id,
                    "current": est_courante,
                    "device": libelle_appareil(agent.as_deref()),
                    "agent": agent,
                    "ip_address": adresse_ip,
                    "created_at": creee_le,
                    "last_activity_at": derniere_activite_le,
                    "expires_at": expire_le,
                    "tenant": {
                        "membership_id": membership_id,
                        "tenant_id": tenant_id,
                        "tenant_name": tenant_nom,
                    },
                })
            },
        )
        .collect();

    (StatusCode::OK, Json(json!({ "sessions": sessions }))).into_response()
}

/// `DELETE /api/v1/auth/sessions/{session_id}` — révoque une session de
/// l'utilisateur connecté (`204`, idempotent). Une session inconnue ou
/// appartenant à un autre utilisateur est traitée comme introuvable sans
/// révéler son existence (`204` sans audit ni modification).
pub async fn revoquer_session_utilisateur(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };

    let Ok(cible) = Uuid::parse_str(session_id.trim()) else {
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "SESSION_NOT_FOUND",
            MESSAGE_SESSION_INTROUVABLE,
            vec![],
        );
    };

    let revoque: Option<(Uuid, Uuid)> = match sqlx::query_as(
        "SELECT tenant_id, membership_id
         FROM iam_revoquer_session($1, $2, $3)",
    )
    .bind(cible)
    .bind(session.user_id)
    .bind(RAISON_REVOCATION_UTILISATEUR)
    .fetch_optional(state.pool())
    .await
    {
        Ok(ligne) => ligne,
        Err(err) => return erreur_interne(&context, &err),
    };

    if let Some((tenant_id, membership_id)) = revoque {
        tracing::info!(
            request_id = %context.request_id,
            user_id = %session.user_id,
            session_id = %cible,
            current_session_id = %session.session_id,
            "iam_session_revoked"
        );
        let metadata = json!({
            "user_id": session.user_id,
            "session_id": cible,
            "membership_id": membership_id,
            "reason": RAISON_REVOCATION_UTILISATEUR,
            "via": "account_sessions",
        });
        let metadata_json = serde_json::to_string(&metadata).unwrap_or_else(|_| "{}".to_string());
        if let Err(err) = auditer_evenement(
            &state,
            &context,
            session.user_id,
            tenant_id,
            crate::audit_matrice::ACTION_SESSION_REVOKED,
            &metadata_json,
        )
        .await
        {
            // La session est déjà révoquée en base : l'échec d'audit est
            // journalisé sans empêcher la révocation.
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_session_revocation_audit_failed"
            );
        }
    }

    StatusCode::NO_CONTENT.into_response()
}

/// `POST /api/v1/auth/sessions/revoke-others` — révoque toutes les sessions
/// actives de l'utilisateur connecté excepté la session courante ; retourne
/// le nombre de sessions révoquées. Chaque révocation est auditée dans le
/// tenant de la session concernée.
pub async fn revoquer_autres_sessions(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };

    let lignes: Vec<(Uuid, Uuid, Uuid)> = match sqlx::query_as(
        "SELECT session_id, tenant_id, membership_id
         FROM iam_revoquer_autres_sessions($1, $2, $3)",
    )
    .bind(session.user_id)
    .bind(session.session_id)
    .bind(RAISON_REVOCATION_AUTRES)
    .fetch_all(state.pool())
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => return erreur_interne(&context, &err),
    };

    let mut revoquees: i64 = 0;
    for (session_id, tenant_id, membership_id) in lignes {
        revoquees += 1;
        tracing::info!(
            request_id = %context.request_id,
            user_id = %session.user_id,
            session_id = %session_id,
            current_session_id = %session.session_id,
            "iam_session_revoked"
        );
        let metadata = json!({
            "user_id": session.user_id,
            "session_id": session_id,
            "membership_id": membership_id,
            "reason": RAISON_REVOCATION_AUTRES,
            "current_session_id": session.session_id,
            "via": "account_sessions",
        });
        let metadata_json = serde_json::to_string(&metadata).unwrap_or_else(|_| "{}".to_string());
        if let Err(err) = auditer_evenement(
            &state,
            &context,
            session.user_id,
            tenant_id,
            crate::audit_matrice::ACTION_SESSION_REVOKED,
            &metadata_json,
        )
        .await
        {
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_session_revocation_audit_failed"
            );
        }
    }

    (StatusCode::OK, Json(json!({ "revoked_count": revoquees }))).into_response()
}
