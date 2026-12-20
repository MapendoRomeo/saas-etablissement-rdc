//! Rôles personnalisés d'un établissement (US-03-02, FR-IAM-005, BR-IAM-02,
//! BR-IAM-03, EC-23, UC-IAM-002, UX-IAM-04/05).
//!
//! Endpoints, tous en session authentifiée valide (`valider_bearer`) :
//! - `GET /api/v1/roles/custom` : rôles personnalisés du tenant courant avec
//!   leurs permissions de tenant, leur portée (« Établissement ») et leur
//!   utilisation (invitations en attente ou acceptées référençant le code) ;
//! - `POST /api/v1/roles/custom` : création d'un rôle (`code`, `name`,
//!   `description`, `permissions`) — permissions de tenant uniquement, code
//!   non réservé à un rôle système ou SaaS, nom non réservé à un rôle système ;
//! - `GET /api/v1/roles/custom/{role_id}` : détail d'un rôle ;
//! - `PUT /api/v1/roles/custom/{role_id}` : modification (nom, description,
//!   permissions ; code immuable) ;
//! - `DELETE /api/v1/roles/custom/{role_id}` : suppression — un rôle utilisé
//!   exige la confirmation explicite `?confirmer=<code>`, sinon `409
//!   ROLE_IN_USE` (il peut être désactivé) ;
//! - `POST /api/v1/roles/custom/{role_id}/activate` et `/deactivate` :
//!   activation et désactivation idempotentes.
//!
//! Toutes les lectures et écritures passent par `TenantDb` (RLS, US-04-01) :
//! un rôle d'un autre tenant est introuvable (`404 ROLE_NOT_FOUND`). Chaque
//! création, modification, activation, désactivation et suppression est
//! auditée (`iam.role_created`, `iam.role_updated`, `iam.role_activated`,
//! `iam.role_deactivated`, `iam.role_deleted`, `resource_type = custom_role`).
//!
//! Limites : le filtrage par permission (`role.read`, `role.create`,
//! `role.update`, `role.delete`) et l'anti-escalade arrivent avec US-03-06 et
//! US-03-04 ; la portée fine (niveaux, grades, sections, classes) arrive avec
//! US-03-03 (portée par défaut : « Établissement »). L'assignation d'un rôle
//! personnalisé à un utilisateur (et la validation du code de rôle à
//! l'invitation) arrive avec US-03-06.

use std::collections::{BTreeSet, HashMap, HashSet};

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    est_permission_saas, est_permission_valide, est_role_saas_reserve, est_role_systeme,
    validate_role_code,
};
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::iam::{erreur_interne, est_violation_unique, reponse_erreur, texte_obligatoire};
use crate::observability::RequestContext;
use crate::session::valider_bearer;
use crate::state::AppState;

const MESSAGE_ROLE_INTROUVABLE: &str = "Le rôle personnalisé demandé est introuvable.";
const MESSAGE_VALIDATION: &str = "Les données du rôle personnalisé sont invalides.";
const MESSAGE_ROLE_UTILISE: &str =
    "Ce rôle personnalisé est utilisé : désactivez-le ou confirmez explicitement sa suppression.";
const MESSAGE_CODE_PRIS: &str = "Un rôle personnalisé de l'établissement utilise déjà ce code.";

/// Portée par défaut d'un rôle personnalisé (la portée fine arrive avec
/// US-03-03) : l'établissement entier, c'est-à-dire le tenant courant.
const PORTEE_ETABLISSEMENT: &str = "tenant";

const ACTION_CREATION: &str = "iam.role_created";
const ACTION_MODIFICATION: &str = "iam.role_updated";
const ACTION_ACTIVATION: &str = "iam.role_activated";
const ACTION_DESACTIVATION: &str = "iam.role_deactivated";
const ACTION_SUPPRESSION: &str = "iam.role_deleted";

/// Ligne de `custom_roles` : `(id, code, name, description, active,
/// created_at, updated_at)` (dates au format ISO 8601 UTC).
type LigneRole = (Uuid, String, String, String, bool, String, String);

/// Rôle personnalisé prêt à être exposé.
struct RolePersonnalise {
    id: Uuid,
    code: String,
    name: String,
    description: String,
    active: bool,
    permissions: Vec<String>,
    used_count: i64,
    created_at: String,
    updated_at: String,
}

impl RolePersonnalise {
    fn en_json(&self) -> Value {
        json!({
            "id": self.id,
            "code": self.code,
            "name": self.name,
            "description": self.description,
            "active": self.active,
            "scope": PORTEE_ETABLISSEMENT,
            "permissions": self.permissions,
            "used": self.used_count > 0,
            "used_count": self.used_count,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        })
    }
}

/// Champs validés d'une création ou d'une modification de rôle.
struct SaisieRole {
    name: String,
    description: String,
    permissions: Vec<String>,
}

/// Charge un rôle personnalisé du tenant courant (RLS) avec ses permissions
/// et son nombre d'utilisations ; `None` s'il est absent ou d'un autre tenant.
async fn charger_role(
    conn: &mut PgConnection,
    role_id: Uuid,
) -> Result<Option<RolePersonnalise>, sqlx::Error> {
    let ligne: Option<LigneRole> = sqlx::query_as(
        "SELECT id, code, name, description, active,
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')
         FROM custom_roles
         WHERE id = $1",
    )
    .bind(role_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, code, name, description, active, created_at, updated_at)) = ligne else {
        return Ok(None);
    };
    let permissions: Vec<String> = sqlx::query_scalar(
        "SELECT permission_code
         FROM custom_role_permissions
         WHERE role_id = $1
         ORDER BY permission_code",
    )
    .bind(role_id)
    .fetch_all(&mut *conn)
    .await?;
    let used_count: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM tenant_invitations
         WHERE role_code = $1 AND status IN ('pending', 'accepted')",
    )
    .bind(&code)
    .fetch_one(&mut *conn)
    .await?;
    Ok(Some(RolePersonnalise {
        id,
        code,
        name,
        description,
        active,
        permissions,
        used_count,
        created_at,
        updated_at,
    }))
}

/// Charge tous les rôles personnalisés du tenant courant (triés par code).
async fn charger_roles(conn: &mut PgConnection) -> Result<Vec<RolePersonnalise>, sqlx::Error> {
    let lignes: Vec<LigneRole> = sqlx::query_as(
        "SELECT id, code, name, description, active,
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')
         FROM custom_roles
         ORDER BY code",
    )
    .fetch_all(&mut *conn)
    .await?;
    let permissions: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT role_id, permission_code
         FROM custom_role_permissions
         ORDER BY role_id, permission_code",
    )
    .fetch_all(&mut *conn)
    .await?;
    let utilisations: Vec<(String, i64)> = sqlx::query_as(
        "SELECT role_code, count(*)
         FROM tenant_invitations
         WHERE status IN ('pending', 'accepted')
         GROUP BY role_code",
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut par_role: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (role_id, permission_code) in permissions {
        par_role.entry(role_id).or_default().push(permission_code);
    }
    let utilisations: HashMap<String, i64> = utilisations.into_iter().collect();

    Ok(lignes
        .into_iter()
        .map(
            |(id, code, name, description, active, created_at, updated_at)| {
                let permissions = par_role.remove(&id).unwrap_or_default();
                let used_count = utilisations.get(&code).copied().unwrap_or(0);
                RolePersonnalise {
                    id,
                    code,
                    name,
                    description,
                    active,
                    permissions,
                    used_count,
                    created_at,
                    updated_at,
                }
            },
        )
        .collect())
}

/// Écrit une entrée du journal d'audit (FR-AUD-002) dans la transaction
/// courante ; `metadata` ne contient aucune donnée sensible.
async fn ecrire_audit(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    acteur: Uuid,
    action: &str,
    role_id: Uuid,
    metadata: &Value,
    request_id: &str,
) -> Result<(), sqlx::Error> {
    let metadata_json = metadata.to_string();
    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, resource_id, metadata, request_id)
         VALUES ($1, $2, $3, $4, 'custom_role', $5, $6::jsonb, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(acteur)
    .bind(action)
    .bind(role_id)
    .bind(&metadata_json)
    .bind(request_id)
    .execute(&mut *conn)
    .await
    .map(|_| ())
}

/// Valide le code d'un rôle à la création (format, réservations système et
/// SaaS) et accumule les messages d'erreur français.
fn valider_code_role(payload: &Value, details: &mut Vec<String>) -> Option<String> {
    match texte_obligatoire(payload, "code") {
        Some(brut) => {
            let code = brut.trim().to_string();
            if !validate_role_code(&code) {
                details.push(
                    "code : Le code de rôle est invalide (majuscules, chiffres et underscore, \
                     2 à 64 caractères)."
                        .to_string(),
                );
                None
            } else if est_role_saas_reserve(&code) {
                details
                    .push("code : Ce code de rôle est réservé à la plateforme SaaS.".to_string());
                None
            } else if est_role_systeme(&code) {
                details.push("code : Ce code de rôle est réservé à un rôle système.".to_string());
                None
            } else {
                Some(code)
            }
        }
        None => {
            details.push("code : Le code de rôle est obligatoire.".to_string());
            None
        }
    }
}

/// Valide les champs `name`, `description` et `permissions` d'un rôle
/// personnalisé (règles pures, sans accès base).
fn valider_champs_role(payload: &Value) -> Result<SaisieRole, Vec<String>> {
    let mut details = Vec::new();

    let name = match texte_obligatoire(payload, "name") {
        Some(brut) => {
            let nom = brut.trim().to_string();
            if nom.is_empty() {
                details.push("name : Le nom du rôle est obligatoire.".to_string());
                String::new()
            } else if nom.chars().count() > 100 {
                details
                    .push("name : Le nom du rôle ne doit pas dépasser 100 caractères.".to_string());
                String::new()
            } else {
                nom
            }
        }
        None => {
            details.push("name : Le nom du rôle est obligatoire.".to_string());
            String::new()
        }
    };

    let description = match texte_obligatoire(payload, "description") {
        Some(brut) => {
            let texte = brut.trim().to_string();
            if texte.is_empty() {
                details.push("description : La description du rôle est obligatoire.".to_string());
                String::new()
            } else if texte.chars().count() > 300 {
                details.push(
                    "description : La description du rôle ne doit pas dépasser 300 caractères."
                        .to_string(),
                );
                String::new()
            } else {
                texte
            }
        }
        None => {
            details.push("description : La description du rôle est obligatoire.".to_string());
            String::new()
        }
    };

    let mut permissions = Vec::new();
    match payload.get("permissions") {
        Some(Value::Array(elements)) if !elements.is_empty() => {
            let mut vues: HashSet<String> = HashSet::new();
            for element in elements {
                let Some(brut) = element.as_str() else {
                    details.push(
                        "permissions : Chaque permission doit être un code de permission de \
                         tenant."
                            .to_string(),
                    );
                    continue;
                };
                let code = brut.trim();
                if code.is_empty() {
                    details.push(
                        "permissions : Chaque permission doit être un code de permission de \
                         tenant."
                            .to_string(),
                    );
                    continue;
                }
                if !vues.insert(code.to_string()) {
                    details.push(format!(
                        "permissions : La permission {code} est présente plusieurs fois."
                    ));
                    continue;
                }
                if est_permission_saas(code) {
                    // BR-IAM-03 / EC-23 : aucune permission globale SaaS dans
                    // un rôle d'établissement.
                    details.push(format!(
                        "permissions : La permission {code} est globale à la plateforme SaaS et \
                         ne peut pas être ajoutée à un rôle d'établissement."
                    ));
                    continue;
                }
                if !est_permission_valide(code) {
                    details.push(format!(
                        "permissions : La permission {code} n'est pas un code de permission \
                         valide."
                    ));
                    continue;
                }
                permissions.push(code.to_string());
            }
        }
        _ => {
            details
                .push("permissions : Sélectionnez au moins une permission de tenant.".to_string());
        }
    }
    permissions.sort();

    if details.is_empty() {
        Ok(SaisieRole {
            name,
            description,
            permissions,
        })
    } else {
        Err(details)
    }
}

/// Contrôles en base : chaque permission existe dans le catalogue des
/// permissions de tenant (hors `saas.*`), et le nom n'est pas celui d'un rôle
/// système (UC-IAM-002 E2).
async fn verifier_catalogue_et_nom(
    conn: &mut PgConnection,
    nom: &str,
    permissions: &[String],
) -> Result<Vec<String>, sqlx::Error> {
    let mut details = Vec::new();
    let catalogue: HashSet<String> =
        sqlx::query_scalar("SELECT code FROM iam_lister_permissions_tenant()")
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .collect();
    for permission in permissions {
        if !catalogue.contains(permission) {
            details.push(format!(
                "permissions : La permission {permission} est inconnue du catalogue des \
                 permissions de l'établissement."
            ));
        }
    }
    let noms_systeme: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT role_name FROM iam_lister_roles_systeme()")
            .fetch_all(&mut *conn)
            .await?;
    let cible = nom.trim().to_lowercase();
    if noms_systeme
        .iter()
        .any(|nom_systeme| nom_systeme.trim().to_lowercase() == cible)
    {
        details.push("name : Ce nom est réservé à un rôle système.".to_string());
    }
    Ok(details)
}

fn reponse_donnees_invalides(context: &RequestContext, details: Vec<String>) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
        MESSAGE_VALIDATION,
        details,
    )
}

fn reponse_role_introuvable(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::NOT_FOUND,
        "ROLE_NOT_FOUND",
        MESSAGE_ROLE_INTROUVABLE,
        vec![],
    )
}

fn id_role_valide(role_id: &str) -> Option<Uuid> {
    Uuid::parse_str(role_id.trim()).ok()
}

/// `GET /api/v1/roles/custom` — rôles personnalisés de l'établissement.
pub async fn lister_roles_personnalises(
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
    let roles = match charger_roles(&mut tx).await {
        Ok(roles) => roles,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }
    let roles_json: Vec<Value> = roles.iter().map(RolePersonnalise::en_json).collect();
    (StatusCode::OK, Json(json!({ "roles": roles_json }))).into_response()
}

/// `GET /api/v1/roles/custom/{role_id}` — détail d'un rôle personnalisé.
pub async fn lire_role_personnalise(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(role_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(role_id) = id_role_valide(&role_id) else {
        return reponse_role_introuvable(&context);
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
    let role = match charger_role(&mut tx, role_id).await {
        Ok(role) => role,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }
    match role {
        Some(role) => (StatusCode::OK, Json(json!({ "role": role.en_json() }))).into_response(),
        None => reponse_role_introuvable(&context),
    }
}

/// `POST /api/v1/roles/custom` — créer un rôle personnalisé.
pub async fn creer_role_personnalise(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };

    let mut details = Vec::new();
    let code = valider_code_role(&payload, &mut details);
    let saisie = match valider_champs_role(&payload) {
        Ok(saisie) => Some(saisie),
        Err(erreurs) => {
            details.extend(erreurs);
            None
        }
    };
    let (Some(code), Some(saisie)) = (code, saisie) else {
        return reponse_donnees_invalides(&context, details);
    };
    if !details.is_empty() {
        return reponse_donnees_invalides(&context, details);
    }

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

    let erreurs_db =
        match verifier_catalogue_et_nom(&mut tx, &saisie.name, &saisie.permissions).await {
            Ok(erreurs) => erreurs,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        };
    if !erreurs_db.is_empty() {
        let _ = tx.rollback().await;
        return reponse_donnees_invalides(&context, erreurs_db);
    }

    let role_id = Uuid::now_v7();
    let insertion = sqlx::query(
        "INSERT INTO custom_roles
             (id, tenant_id, code, name, description, active, created_by, updated_by)
         VALUES ($1, $2, $3, $4, $5, true, $6, $6)",
    )
    .bind(role_id)
    .bind(session.tenant_id)
    .bind(&code)
    .bind(&saisie.name)
    .bind(&saisie.description)
    .bind(session.user_id)
    .execute(&mut *tx)
    .await;
    match insertion {
        Ok(_) => {}
        Err(err) if est_violation_unique(&err) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::CONFLICT,
                "ROLE_CODE_TAKEN",
                MESSAGE_CODE_PRIS,
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    for permission in &saisie.permissions {
        let ajout = sqlx::query(
            "INSERT INTO custom_role_permissions
                 (id, tenant_id, role_id, permission_code, permission_global)
             VALUES ($1, $2, $3, $4, false)",
        )
        .bind(Uuid::now_v7())
        .bind(session.tenant_id)
        .bind(role_id)
        .bind(permission)
        .execute(&mut *tx)
        .await;
        if let Err(err) = ajout {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let metadata = json!({
        "code": code,
        "name": saisie.name,
        "permissions": saisie.permissions,
        "permission_count": saisie.permissions.len(),
    });
    if let Err(err) = ecrire_audit(
        &mut tx,
        session.tenant_id,
        session.user_id,
        ACTION_CREATION,
        role_id,
        &metadata,
        &context.request_id,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let role = match charger_role(&mut tx, role_id).await {
        Ok(Some(role)) => role,
        Ok(None) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &"rôle créé introuvable dans la transaction");
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (StatusCode::CREATED, Json(json!({ "role": role.en_json() }))).into_response()
}

/// `PUT /api/v1/roles/custom/{role_id}` — modifier un rôle personnalisé.
pub async fn modifier_role_personnalise(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(role_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(role_id) = id_role_valide(&role_id) else {
        return reponse_role_introuvable(&context);
    };

    let saisie = match valider_champs_role(&payload) {
        Ok(saisie) => saisie,
        Err(details) => return reponse_donnees_invalides(&context, details),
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

    let verrou: Result<Option<(String, String)>, sqlx::Error> =
        sqlx::query_as("SELECT code, name FROM custom_roles WHERE id = $1 FOR UPDATE")
            .bind(role_id)
            .fetch_optional(&mut *tx)
            .await;
    let (code_actuel, _nom_actuel) = match verrou {
        Ok(Some(ligne)) => ligne,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_role_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Le code d'un rôle n'est pas modifiable.
    if let Some(Value::String(code_soumis)) = payload.get("code")
        && code_soumis.trim() != code_actuel
    {
        let _ = tx.rollback().await;
        return reponse_donnees_invalides(
            &context,
            vec!["code : Le code d'un rôle n'est pas modifiable.".to_string()],
        );
    }

    let erreurs_db =
        match verifier_catalogue_et_nom(&mut tx, &saisie.name, &saisie.permissions).await {
            Ok(erreurs) => erreurs,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        };
    if !erreurs_db.is_empty() {
        let _ = tx.rollback().await;
        return reponse_donnees_invalides(&context, erreurs_db);
    }

    let anciennes: Vec<String> = match sqlx::query_scalar(
        "SELECT permission_code
         FROM custom_role_permissions
         WHERE role_id = $1
         ORDER BY permission_code",
    )
    .bind(role_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(permissions) => permissions,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let anciennes_ensemble: BTreeSet<String> = anciennes.iter().cloned().collect();
    let nouvelles_ensemble: BTreeSet<String> = saisie.permissions.iter().cloned().collect();
    let ajoutees: Vec<String> = nouvelles_ensemble
        .difference(&anciennes_ensemble)
        .cloned()
        .collect();
    let retirees: Vec<String> = anciennes_ensemble
        .difference(&nouvelles_ensemble)
        .cloned()
        .collect();

    if let Err(err) = sqlx::query("DELETE FROM custom_role_permissions WHERE role_id = $1")
        .bind(role_id)
        .execute(&mut *tx)
        .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    for permission in &saisie.permissions {
        let ajout = sqlx::query(
            "INSERT INTO custom_role_permissions
                 (id, tenant_id, role_id, permission_code, permission_global)
             VALUES ($1, $2, $3, $4, false)",
        )
        .bind(Uuid::now_v7())
        .bind(session.tenant_id)
        .bind(role_id)
        .bind(permission)
        .execute(&mut *tx)
        .await;
        if let Err(err) = ajout {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    if let Err(err) = sqlx::query(
        "UPDATE custom_roles
         SET name = $2,
             description = $3,
             updated_by = $4,
             updated_at = now(),
             version = version + 1
         WHERE id = $1",
    )
    .bind(role_id)
    .bind(&saisie.name)
    .bind(&saisie.description)
    .bind(session.user_id)
    .execute(&mut *tx)
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let metadata = json!({
        "code": code_actuel,
        "name": saisie.name,
        "permissions": saisie.permissions,
        "permissions_added": ajoutees,
        "permissions_removed": retirees,
        "permission_count": saisie.permissions.len(),
    });
    if let Err(err) = ecrire_audit(
        &mut tx,
        session.tenant_id,
        session.user_id,
        ACTION_MODIFICATION,
        role_id,
        &metadata,
        &context.request_id,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let role = match charger_role(&mut tx, role_id).await {
        Ok(Some(role)) => role,
        Ok(None) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &"rôle modifié introuvable dans la transaction");
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (StatusCode::OK, Json(json!({ "role": role.en_json() }))).into_response()
}

/// Bascule idempotente de l'état actif d'un rôle personnalisé.
async fn basculer_activation(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    role_id: &str,
    actif: bool,
) -> Response {
    let session = match valider_bearer(state, context, headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(role_id) = id_role_valide(role_id) else {
        return reponse_role_introuvable(context);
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
        Err(err) => return erreur_interne(context, &err),
    };
    let verrou: Result<Option<(String, String, bool)>, sqlx::Error> =
        sqlx::query_as("SELECT code, name, active FROM custom_roles WHERE id = $1 FOR UPDATE")
            .bind(role_id)
            .fetch_optional(&mut *tx)
            .await;
    let (code, name, etat_actuel) = match verrou {
        Ok(Some(ligne)) => ligne,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_role_introuvable(context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    };

    if etat_actuel != actif {
        if let Err(err) = sqlx::query(
            "UPDATE custom_roles
             SET active = $2,
                 updated_by = $3,
                 updated_at = now(),
                 version = version + 1
             WHERE id = $1",
        )
        .bind(role_id)
        .bind(actif)
        .bind(session.user_id)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
        let metadata = json!({ "code": code, "name": name });
        let action = if actif {
            ACTION_ACTIVATION
        } else {
            ACTION_DESACTIVATION
        };
        if let Err(err) = ecrire_audit(
            &mut tx,
            session.tenant_id,
            session.user_id,
            action,
            role_id,
            &metadata,
            &context.request_id,
        )
        .await
        {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    }

    let role = match charger_role(&mut tx, role_id).await {
        Ok(Some(role)) => role,
        Ok(None) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &"rôle introuvable dans la transaction");
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(context, &err);
    }
    (StatusCode::OK, Json(json!({ "role": role.en_json() }))).into_response()
}

/// `POST /api/v1/roles/custom/{role_id}/activate` — réactiver un rôle.
pub async fn activer_role_personnalise(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(role_id): Path<String>,
) -> Response {
    basculer_activation(&state, &context, &headers, &role_id, true).await
}

/// `POST /api/v1/roles/custom/{role_id}/deactivate` — désactiver un rôle
/// (possible même s'il est utilisé).
pub async fn desactiver_role_personnalise(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(role_id): Path<String>,
) -> Response {
    basculer_activation(&state, &context, &headers, &role_id, false).await
}

/// `DELETE /api/v1/roles/custom/{role_id}` — supprimer un rôle personnalisé.
/// Un rôle utilisé exige `?confirmer=<code>` ; sans confirmation, `409
/// ROLE_IN_USE` (la désactivation reste possible).
pub async fn supprimer_role_personnalise(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(role_id): Path<String>,
    Query(requete): Query<HashMap<String, String>>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(role_id) = id_role_valide(&role_id) else {
        return reponse_role_introuvable(&context);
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

    let verrou: Result<Option<(String, String)>, sqlx::Error> =
        sqlx::query_as("SELECT code, name FROM custom_roles WHERE id = $1 FOR UPDATE")
            .bind(role_id)
            .fetch_optional(&mut *tx)
            .await;
    let (code, name) = match verrou {
        Ok(Some(ligne)) => ligne,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_role_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    let used_count: i64 = match sqlx::query_scalar(
        "SELECT count(*)
         FROM tenant_invitations
         WHERE role_code = $1 AND status IN ('pending', 'accepted')",
    )
    .bind(&code)
    .fetch_one(&mut *tx)
    .await
    {
        Ok(nombre) => nombre,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    let confirme = requete
        .get("confirmer")
        .map(|valeur| valeur.trim() == code)
        .unwrap_or(false);
    if used_count > 0 && !confirme {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::CONFLICT,
            "ROLE_IN_USE",
            MESSAGE_ROLE_UTILISE,
            vec![format!(
                "Utilisé par {used_count} invitation(s) ou utilisateur(s) : désactivez le rôle \
                 ou confirmez sa suppression avec son code."
            )],
        );
    }

    let permissions: Vec<String> = match sqlx::query_scalar(
        "SELECT permission_code
         FROM custom_role_permissions
         WHERE role_id = $1
         ORDER BY permission_code",
    )
    .bind(role_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(permissions) => permissions,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    let metadata = json!({
        "code": code,
        "name": name,
        "permissions": permissions,
        "was_used": used_count > 0,
        "used_count": used_count,
    });
    if let Err(err) = ecrire_audit(
        &mut tx,
        session.tenant_id,
        session.user_id,
        ACTION_SUPPRESSION,
        role_id,
        &metadata,
        &context.request_id,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = sqlx::query("DELETE FROM custom_roles WHERE id = $1")
        .bind(role_id)
        .execute(&mut *tx)
        .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }
    StatusCode::NO_CONTENT.into_response()
}
