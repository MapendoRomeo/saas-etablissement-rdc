//! Catalogue de permissions et rôles système (US-03-01, US-03-04, US-03-06,
//! FR-IAM-004, FR-IAM-012, PRD § 9).
//!
//! - `GET /api/v1/roles` (`role.read`) : les rôles système de tenant fournis
//!   prêts à l'emploi avec leurs permissions (lecture seule, non modifiables
//!   par un tenant). Les rôles globaux SaaS (`SUPER_ADMIN`,
//!   `SUPER_COMPTABLE`) ne sont jamais exposés ici : ils sont totalement
//!   séparés des rôles de tenant.
//! - `GET /api/v1/permissions` (`role.read`) : le catalogue des permissions de
//!   tenant (`domaine.action`) ; le domaine global `saas.*` est exclu. La
//!   réponse porte aussi `attributable` (US-03-04, FR-IAM-006) : les codes que
//!   l'acteur détient et peut donc attribuer à un rôle personnalisé
//!   (`iam::escalade`), triés.
//!
//! Les deux endpoints exigent une session authentifiée valide
//! (`valider_bearer`, sinon `401 SESSION_INVALID`) et la permission
//! `role.read` (US-03-06, sinon `403 FORBIDDEN`). Les droits de l'acteur sont
//! résolus dans la transaction de tenant (`charger_droits_acteur`) : le
//! propriétaire détient les 91 permissions, un autre membre celles de ses
//! rôles attribués (l'attribution de rôles est portée par
//! `attributions_roles`).

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use kernel::{TenantId, UserId};
use serde_json::{Value, json};

use crate::attributions_roles::{PERMISSION_ROLE_READ, charger_droits_acteur, exiger_permission};
use crate::iam::erreur_interne;
use crate::observability::RequestContext;
use crate::session::valider_bearer;
use crate::state::AppState;

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour gérer les rôles de cet établissement.";

/// Ligne renvoyée par `iam_lister_roles_systeme` : `(role_code, role_name,
/// role_description, secondary_only, permission_code)` — une ligne par couple
/// rôle × permission (`permission_code` NULL pour un rôle sans permission).
type LigneRoleSysteme = (String, String, String, bool, Option<String>);

/// Ligne renvoyée par `iam_lister_permissions_tenant` :
/// `(code, domain, description)`.
type LignePermission = (String, String, String);

/// `GET /api/v1/roles` — rôles système de tenant et leurs permissions.
pub async fn lister_roles_systeme(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };
    if let Err(reponse) = exiger_permission(
        &mut tx,
        &context,
        &session,
        PERMISSION_ROLE_READ,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }

    let lignes: Vec<LigneRoleSysteme> = match sqlx::query_as(
        "SELECT role_code, role_name, role_description, secondary_only, permission_code
         FROM iam_lister_roles_systeme()",
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    let mut groupes: Vec<(String, String, String, bool, Vec<String>)> = Vec::new();
    for (role_code, role_name, role_description, secondary_only, permission_code) in lignes {
        let nouvelle = match groupes.last() {
            Some(dernier) => dernier.0 != role_code,
            None => true,
        };
        if nouvelle {
            groupes.push((
                role_code,
                role_name,
                role_description,
                secondary_only,
                Vec::new(),
            ));
        }
        if let (Some(permission), Some(groupe)) = (permission_code, groupes.last_mut()) {
            groupe.4.push(permission);
        }
    }

    let roles: Vec<Value> = groupes
        .into_iter()
        .map(|(code, name, description, secondary_only, permissions)| {
            json!({
                "code": code,
                "name": name,
                "description": description,
                "secondary_only": secondary_only,
                "permissions": permissions,
            })
        })
        .collect();

    (StatusCode::OK, Json(json!({ "roles": roles }))).into_response()
}

/// `GET /api/v1/permissions` — catalogue des permissions de tenant et codes
/// attribuables par l'acteur (US-03-04).
pub async fn lister_permissions_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };
    if let Err(reponse) = exiger_permission(
        &mut tx,
        &context,
        &session,
        PERMISSION_ROLE_READ,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    let lignes: Vec<LignePermission> = match sqlx::query_as(
        "SELECT code, domain, description
         FROM iam_lister_permissions_tenant()",
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let droits = match charger_droits_acteur(&mut tx, session.tenant_id, session.user_id).await {
        Ok(droits) => droits,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    let permissions: Vec<Value> = lignes
        .into_iter()
        .map(|(code, domain, description)| {
            json!({
                "code": code,
                "domain": domain,
                "description": description,
            })
        })
        .collect();
    let attribuable: Vec<String> = droits.permissions.into_iter().collect();

    (
        StatusCode::OK,
        Json(json!({
            "permissions": permissions,
            "attributable": attribuable,
        })),
    )
        .into_response()
}
