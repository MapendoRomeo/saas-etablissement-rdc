//! Rôles personnalisés d'un établissement (US-03-02, US-03-03, US-03-04,
//! US-03-06, FR-IAM-005, FR-IAM-006, FR-IAM-008, FR-IAM-014, BR-IAM-02,
//! BR-IAM-03, EC-23, UC-IAM-002, UX-IAM-04/05/06, architecture § 7.3).
//!
//! Endpoints, tous en session authentifiée valide (`valider_bearer`) et
//! soumis à une permission du catalogue :
//! - `GET /api/v1/roles/custom` (`role.read`) : rôles personnalisés du tenant
//!   courant avec leurs permissions de tenant, leur portée (`scope` = `tenant`
//!   ou `restricted` et liste `scopes`) et leur utilisation (invitations en
//!   attente ou acceptées référençant le code) ; filtre serveur facultatif
//!   `?scope_type=<type>&scope_id=<uuid>` ne renvoyant que les rôles
//!   applicables à la cible (rôles de portée « Établissement » + rôles dont
//!   une portée correspond au type et, le cas échéant, à l'identifiant) ;
//! - `POST /api/v1/roles/custom` (`role.create`) : création d'un rôle (`code`,
//!   `name`, `description`, `permissions`, `scopes` facultatif) — permissions
//!   de tenant uniquement, code non réservé à un rôle système ou SaaS, nom
//!   non réservé à un rôle système ; `scopes` cible école, campus, niveau,
//!   grade, section ou classe (identifiant facultatif) et son absence ou une
//!   liste vide vaut portée « Établissement » ;
//! - `GET /api/v1/roles/custom/{role_id}` (`role.read`) : détail d'un rôle ;
//! - `PUT /api/v1/roles/custom/{role_id}` (`role.update`) : modification (nom,
//!   description, permissions, portée ; code immuable). `version` est celle qu'a
//!   rendue la lecture, sinon `409 VERSION_CONFLICT` ;
//! - `DELETE /api/v1/roles/custom/{role_id}` (`role.delete`) : suppression —
//!   un rôle utilisé exige la confirmation explicite `?confirmer=<code>`,
//!   sinon `409 ROLE_IN_USE` (il peut être désactivé) ;
//! - `POST /api/v1/roles/custom/{role_id}/activate` et `/deactivate`
//!   (`role.update`) : activation et désactivation idempotentes.
//!
//! Anti-escalade (US-03-04, FR-IAM-006, architecture § 7.3) : à la création
//! comme à la modification, le rôle résultant ne peut contenir que des
//! permissions détenues par l'acteur et sa portée ne peut pas dépasser celle
//! de l'acteur (`iam::escalade::verifier_attribution`). Un rôle existant ne se
//! modifie, ne se désactive, ne se réactive ni ne se supprime que par qui
//! pourrait l'accorder tel qu'il est. Un refus renvoie `403
//! PRIVILEGE_ESCALATION` avec un message générique (seuls les champs en cause
//! sont signalés, sans détailler les droits détenus) et est audité
//! (`iam.privilege_escalation_refused`). Les droits de l'acteur sont résolus
//! depuis l'appartenance active par `charger_droits_acteur` (US-03-06) : le
//! propriétaire de l'établissement (`is_owner = true`, équivalent PROMOTEUR)
//! détient les 91 permissions de tenant en portée Établissement ; un autre
//! membre détient l'union des permissions de ses rôles attribués, dans les
//! portées effectives de ces rôles.
//!
//! Modifier ou réactiver un rôle sensible change d'un coup les droits de ceux
//! qui le portent : l'identité doit être confirmée (`401 STEP_UP_REQUIRED`,
//! architecture § 7.4). Le créer ne le demande pas : personne ne le porte encore.
//!
//! Toutes les lectures et écritures passent par `TenantDb` (RLS, US-04-01) :
//! un rôle d'un autre tenant est introuvable (`404 ROLE_NOT_FOUND`). Chaque
//! création, modification, activation, désactivation et suppression est
//! auditée (`iam.role_created`, `iam.role_updated`, `iam.role_activated`,
//! `iam.role_deactivated`, `iam.role_deleted`, `resource_type = custom_role`) ;
//! une modification effective de portée produit en plus une entrée dédiée
//! `iam.role_scope_updated` (portées avant/après et différentiel).
//!
//! Limites : la décision `iam::portee::autoriser` (permission + portée, refus
//! d'une ressource hors portée) et le filtrage des listes métier par portée
//! seront branchés sur les premières routes de ressources scolaires (US-06 et
//! suivantes) — ce module en livre le modèle, la persistance, le filtre serveur
//! de la liste des rôles et l'audit. Les entités ciblées par `scope_id`
//! (école, campus, niveau, grade, section, classe) n'ont pas encore de tables.
//! L'attribution d'un rôle à un utilisateur est portée par
//! `attributions_roles` (US-03-06).

use std::collections::{BTreeSet, HashMap, HashSet};

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    EcartEscalade, PorteeCible, TypePortee, est_permission_saas, est_permission_valide,
    est_role_saas_reserve, est_role_systeme, portee_couvre_cible, validate_role_code,
    verifier_attribution,
};
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use sqlx::PgConnection;
use tenant_db::TenantTx;
use uuid::Uuid;

use crate::alertes_compte::role_modifie;
use crate::attributions_roles::{
    PERMISSION_ROLE_CREATE, PERMISSION_ROLE_DELETE, PERMISSION_ROLE_READ, PERMISSION_ROLE_UPDATE,
    charger_droits_acteur, confirmer_octroi, exiger_permission,
};
use crate::iam::{erreur_interne, est_violation_unique, reponse_erreur, texte_obligatoire};
use crate::observability::RequestContext;
use crate::requete::ErreurApi;
use crate::session::{ContexteSession, valider_bearer};
use crate::state::AppState;

const MESSAGE_ROLE_INTROUVABLE: &str = "Le rôle personnalisé demandé est introuvable.";
const MESSAGE_VALIDATION: &str = "Les données du rôle personnalisé sont invalides.";
const MESSAGE_ROLE_UTILISE: &str =
    "Ce rôle personnalisé est utilisé : désactivez-le ou confirmez explicitement sa suppression.";
const MESSAGE_CODE_PRIS: &str = "Un rôle personnalisé de l'établissement utilise déjà ce code.";
const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour gérer les rôles de cet établissement.";
const MESSAGE_ROLE_HORS_DROITS: &str = "Ce rôle donne des droits que vous ne détenez pas, ou au-delà de votre portée : vous ne pouvez pas \
     le changer.";
const MESSAGE_ESCALADE: &str =
    "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.";

/// Valeur de `scope` lorsque le rôle couvre tout l'établissement (tenant).
pub const PORTEE_ETABLISSEMENT: &str = "tenant";
/// Valeur de `scope` lorsqu'au moins une cible de portée restreint le rôle.
pub const PORTEE_RESTREINTE: &str = "restricted";
/// Nombre maximal de cibles de portée portées par un rôle.
const MAX_PORTEES: usize = 50;

const ACTION_CREATION: &str = crate::audit_matrice::ACTION_ROLE_CREATED;
const ACTION_MODIFICATION: &str = crate::audit_matrice::ACTION_ROLE_UPDATED;
const ACTION_MODIFICATION_PORTEE: &str = crate::audit_matrice::ACTION_ROLE_SCOPE_UPDATED;
const ACTION_ACTIVATION: &str = crate::audit_matrice::ACTION_ROLE_ACTIVATED;
const ACTION_DESACTIVATION: &str = crate::audit_matrice::ACTION_ROLE_DEACTIVATED;
const ACTION_SUPPRESSION: &str = crate::audit_matrice::ACTION_ROLE_DELETED;
const ACTION_ESCALADE_REFUSEE: &str = crate::audit_matrice::ACTION_PRIVILEGE_ESCALATION_REFUSED;

/// Ligne de `custom_roles` : `(id, code, name, description, active,
/// created_at, updated_at, version)` (dates au format ISO 8601 UTC).
type LigneRole = (Uuid, String, String, String, bool, String, String, i64);

/// Rôle personnalisé prêt à être exposé.
struct RolePersonnalise {
    id: Uuid,
    code: String,
    name: String,
    description: String,
    active: bool,
    scopes: Vec<PorteeCible>,
    permissions: Vec<String>,
    /// Une de ses permissions agit sur l'argent : qui le porte doit avoir un second
    /// facteur (`iam_permission_d_argent`).
    mfa_required: bool,
    used_count: i64,
    created_at: String,
    updated_at: String,
    version: i64,
}

fn portee_en_json(portee: &PorteeCible) -> Value {
    json!({
        "type": portee.scope_type.as_str(),
        "id": portee.scope_id,
    })
}

pub fn portees_en_json(portees: &[PorteeCible]) -> Vec<Value> {
    portees.iter().map(portee_en_json).collect()
}

impl RolePersonnalise {
    fn en_json(&self) -> Value {
        let scope = if self.scopes.is_empty() {
            PORTEE_ETABLISSEMENT
        } else {
            PORTEE_RESTREINTE
        };
        json!({
            "id": self.id,
            "code": self.code,
            "name": self.name,
            "description": self.description,
            "active": self.active,
            "scope": scope,
            "scopes": portees_en_json(&self.scopes),
            "permissions": self.permissions,
            "mfa_required": self.mfa_required,
            "used": self.used_count > 0,
            "used_count": self.used_count,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
            "version": self.version,
        })
    }
}

/// Champs validés d'une création ou d'une modification de rôle.
struct SaisieRole {
    name: String,
    description: String,
    permissions: Vec<String>,
    scopes: Vec<PorteeCible>,
}

/// Traduit un type de portée lu en base ; une valeur inconnue (impossible
/// grâce au CHECK de la migration 0014) est signalée comme erreur de décodage.
pub fn decoder_type_portee(scope_type: &str) -> Result<TypePortee, sqlx::Error> {
    TypePortee::parse(scope_type).ok_or_else(|| {
        sqlx::Error::Decode(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("type de portée inconnu en base : {scope_type}"),
        )))
    })
}

/// Charge les portées d'un rôle (triées : type puis identifiant).
async fn charger_portees(
    conn: &mut PgConnection,
    role_id: Uuid,
) -> Result<Vec<PorteeCible>, sqlx::Error> {
    let lignes: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT scope_type, scope_id
         FROM custom_role_scopes
         WHERE role_id = $1",
    )
    .bind(role_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut portees = Vec::with_capacity(lignes.len());
    for (scope_type, scope_id) in lignes {
        portees.push(PorteeCible {
            scope_type: decoder_type_portee(&scope_type)?,
            scope_id,
        });
    }
    portees.sort();
    Ok(portees)
}

/// Enregistre les portées d'un rôle (après suppression des anciennes).
async fn enregistrer_portees(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    role_id: Uuid,
    portees: &[PorteeCible],
) -> Result<(), sqlx::Error> {
    for portee in portees {
        sqlx::query(
            "INSERT INTO custom_role_scopes
                 (id, tenant_id, role_id, scope_type, scope_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(role_id)
        .bind(portee.scope_type.as_str())
        .bind(portee.scope_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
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
                to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                version
         FROM custom_roles
         WHERE id = $1",
    )
    .bind(role_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, code, name, description, active, created_at, updated_at, version)) = ligne else {
        return Ok(None);
    };
    let permissions: Vec<(String, bool)> = sqlx::query_as(
        "SELECT permission_code, iam_permission_d_argent(permission_code)
         FROM custom_role_permissions
         WHERE role_id = $1
         ORDER BY permission_code",
    )
    .bind(role_id)
    .fetch_all(&mut *conn)
    .await?;
    let mfa_required = permissions.iter().any(|(_, argent)| *argent);
    let permissions = permissions.into_iter().map(|(code, _)| code).collect();
    let scopes = charger_portees(&mut *conn, role_id).await?;
    let used_count = compter_utilisations(conn, Some(role_id))
        .await?
        .remove(&role_id)
        .unwrap_or(0);
    Ok(Some(RolePersonnalise {
        id,
        code,
        name,
        description,
        active,
        scopes,
        permissions,
        mfa_required,
        used_count,
        created_at,
        updated_at,
        version,
    }))
}

/// Utilisations de chaque rôle personnalisé : les membres qui le portent, invités ou
/// non, et les invitations en attente qui le donneront.
async fn compter_utilisations(
    conn: &mut PgConnection,
    role_id: Option<Uuid>,
) -> Result<HashMap<Uuid, i64>, sqlx::Error> {
    let lignes: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT r.id,
                (SELECT count(*) FROM membership_role_assignments a
                  WHERE a.custom_role_id = r.id)
              + (SELECT count(*) FROM tenant_invitations i
                  WHERE i.status = 'pending' AND i.expires_at > now()
                    AND (i.role_code = r.code OR i.role_grants
                         @> jsonb_build_array(jsonb_build_object('role_code', r.code))))
           FROM custom_roles r
          WHERE $1::uuid IS NULL OR r.id = $1",
    )
    .bind(role_id)
    .fetch_all(conn)
    .await?;
    Ok(lignes.into_iter().collect())
}

/// Charge tous les rôles personnalisés du tenant courant (triés par code).
async fn charger_roles(conn: &mut PgConnection) -> Result<Vec<RolePersonnalise>, sqlx::Error> {
    let lignes: Vec<LigneRole> = sqlx::query_as(
        "SELECT id, code, name, description, active,
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                version
         FROM custom_roles
         ORDER BY code",
    )
    .fetch_all(&mut *conn)
    .await?;
    let permissions: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT role_id, permission_code, iam_permission_d_argent(permission_code)
         FROM custom_role_permissions
         ORDER BY role_id, permission_code",
    )
    .fetch_all(&mut *conn)
    .await?;
    let portees: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT role_id, scope_type, scope_id
         FROM custom_role_scopes
         ORDER BY role_id, scope_type, scope_id NULLS FIRST",
    )
    .fetch_all(&mut *conn)
    .await?;
    let utilisations = compter_utilisations(conn, None).await?;

    let mut par_role: HashMap<Uuid, (Vec<String>, bool)> = HashMap::new();
    for (role_id, permission_code, argent) in permissions {
        let (codes, mfa_required) = par_role.entry(role_id).or_default();
        codes.push(permission_code);
        *mfa_required |= argent;
    }
    let mut portees_par_role: HashMap<Uuid, Vec<PorteeCible>> = HashMap::new();
    for (role_id, scope_type, scope_id) in portees {
        portees_par_role
            .entry(role_id)
            .or_default()
            .push(PorteeCible {
                scope_type: decoder_type_portee(&scope_type)?,
                scope_id,
            });
    }
    for portees_role in portees_par_role.values_mut() {
        portees_role.sort();
    }
    Ok(lignes
        .into_iter()
        .map(
            |(id, code, name, description, active, created_at, updated_at, version)| {
                let (permissions, mfa_required) = par_role.remove(&id).unwrap_or_default();
                let scopes = portees_par_role.remove(&id).unwrap_or_default();
                let used_count = utilisations.get(&id).copied().unwrap_or(0);
                RolePersonnalise {
                    id,
                    code,
                    name,
                    description,
                    active,
                    scopes,
                    permissions,
                    mfa_required,
                    used_count,
                    created_at,
                    updated_at,
                    version,
                }
            },
        )
        .collect())
}

/// Écrit une entrée du journal d'audit (FR-AUD-002) dans la transaction
/// courante ; `metadata` ne contient aucune donnée sensible. `role_id` est
/// absent lorsque le rôle n'existe pas encore (tentative de création refusée).
#[allow(clippy::too_many_arguments)]
async fn ecrire_audit(
    conn: &mut PgConnection,
    contexte: &crate::journal_audit::ContexteAudit<'_>,
    action: &str,
    role_id: Option<Uuid>,
    avant: Option<&Value>,
    apres: Option<&Value>,
    metadata: &Value,
) -> Result<(), sqlx::Error> {
    crate::journal_audit::ecrire_evenement(
        conn,
        contexte,
        crate::journal_audit::EntreeAudit {
            action,
            ressource_type: "custom_role",
            ressource_id: role_id,
            avant,
            apres,
            metadata,
        },
    )
    .await
}

/// Refuse une tentative d'attribution supérieure aux droits de l'acteur
/// (US-03-04, FR-IAM-006) : l'entrée d'audit
/// `iam.privilege_escalation_refused` est écrite puis la transaction est
/// validée pour que le refus persiste, avant de renvoyer `403
/// PRIVILEGE_ESCALATION`. Seuls les champs en cause sont signalés ; le détail
/// des droits détenus par l'acteur n'est jamais exposé.
#[allow(clippy::too_many_arguments)]
async fn refuser_escalade(
    mut tx: TenantTx<'_>,
    context: &RequestContext,
    session: &ContexteSession,
    role_id: Option<Uuid>,
    code: &str,
    name: &str,
    permissions: &[String],
    scopes: &[PorteeCible],
    ecart: &EcartEscalade,
    role_existant: bool,
) -> Response {
    let metadata = json!({
        "code": code,
        "name": name,
        "permissions": permissions,
        "permissions_not_held": ecart.permissions_manquantes,
        "scopes": portees_en_json(scopes),
        "scope_exceeded": ecart.portee_depassee,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        ACTION_ESCALADE_REFUSEE,
        role_id,
        None,
        None,
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(context, &err);
    }
    if let Err(err) = tx.commit().await {
        return erreur_interne(context, &err);
    }
    if role_existant {
        return reponse_erreur(
            context,
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
            MESSAGE_ROLE_HORS_DROITS,
            vec![],
        );
    }
    let mut details = Vec::new();
    if !ecart.permissions_manquantes.is_empty() {
        details.push(
            "permissions : Un rôle ne peut contenir que des permissions que vous détenez."
                .to_string(),
        );
    }
    if ecart.portee_depassee {
        details.push(
            "scopes : La portée demandée ne peut pas dépasser la portée qui vous est attribuée."
                .to_string(),
        );
    }
    reponse_erreur(
        context,
        StatusCode::FORBIDDEN,
        "PRIVILEGE_ESCALATION",
        MESSAGE_ESCALADE,
        details,
    )
}

/// Écart entre les droits de l'acteur et ceux que ce rôle donne aujourd'hui ;
/// `None` s'il pourrait l'accorder tel quel, donc aussi le changer.
async fn ecart_sur_role(
    conn: &mut PgConnection,
    session: &ContexteSession,
    permissions: &[String],
    portees: &[PorteeCible],
) -> Result<Option<EcartEscalade>, sqlx::Error> {
    let droits = charger_droits_acteur(conn, session.tenant_id, session.user_id).await?;
    Ok(verifier_attribution(&droits, None, permissions, portees).err())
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

/// Valide la liste facultative `scopes` d'un rôle personnalisé : chaque cible
/// précise un type de portée (`school`, `campus`, `education_level`, `grade`,
/// `section` ou `class`) et facultativement l'identifiant de l'entité visée.
/// Absence ou liste vide = portée « Établissement ». Les erreurs sont
/// accumulées avec le préfixe `scopes : `.
pub fn valider_portees(payload: &Value, details: &mut Vec<String>) -> Vec<PorteeCible> {
    let Some(valeur) = payload.get("scopes") else {
        return Vec::new();
    };
    if valeur.is_null() {
        return Vec::new();
    }
    let Some(elements) = valeur.as_array() else {
        details.push("scopes : La portée doit être une liste de cibles { type, id }.".to_string());
        return Vec::new();
    };
    if elements.len() > MAX_PORTEES {
        details.push(format!(
            "scopes : Une portée ne doit pas dépasser {MAX_PORTEES} cibles."
        ));
        return Vec::new();
    }

    let mut portees = Vec::new();
    let mut vues: HashSet<PorteeCible> = HashSet::new();
    for element in elements {
        let Some(objet) = element.as_object() else {
            details.push(
                "scopes : Chaque portée doit préciser un type et un identifiant facultatif."
                    .to_string(),
            );
            continue;
        };
        if objet.keys().any(|cle| cle != "type" && cle != "id") {
            details.push("scopes : Chaque portée n'accepte que les champs type et id.".to_string());
            continue;
        }
        let type_brut = objet
            .get("type")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if type_brut.is_empty() {
            details.push(
                "scopes : Chaque portée doit préciser un type (school, campus, education_level, \
                 grade, section ou class)."
                    .to_string(),
            );
            continue;
        }
        if type_brut == PORTEE_ETABLISSEMENT {
            details.push(
                "scopes : Le type de portée « tenant » n'est pas autorisé ; laissez la liste \
                 vide pour une portée Établissement."
                    .to_string(),
            );
            continue;
        }
        let Some(scope_type) = TypePortee::parse(type_brut) else {
            details.push(format!(
                "scopes : Le type de portée « {type_brut} » est invalide (school, campus, \
                 education_level, grade, section ou class)."
            ));
            continue;
        };
        let scope_id = match objet.get("id") {
            None | Some(Value::Null) => None,
            Some(Value::String(brut)) if brut.trim().is_empty() => None,
            Some(Value::String(brut)) => match Uuid::parse_str(brut.trim()) {
                Ok(id) => Some(id),
                Err(_) => {
                    details.push(format!(
                        "scopes : L'identifiant de la portée {} n'est pas un identifiant valide.",
                        scope_type.as_str()
                    ));
                    continue;
                }
            },
            Some(_) => {
                details.push(format!(
                    "scopes : L'identifiant de la portée {} n'est pas un identifiant valide.",
                    scope_type.as_str()
                ));
                continue;
            }
        };
        let portee = PorteeCible {
            scope_type,
            scope_id,
        };
        if !vues.insert(portee) {
            let description = match scope_id {
                Some(id) => format!("{} ({id})", scope_type.as_str()),
                None => scope_type.as_str().to_string(),
            };
            details.push(format!(
                "scopes : La portée {description} figure plusieurs fois."
            ));
            continue;
        }
        portees.push(portee);
    }
    portees.sort();
    portees
}

/// Valide les champs `name`, `description`, `permissions` et `scopes` d'un rôle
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
    let scopes = valider_portees(payload, &mut details);

    if details.is_empty() {
        Ok(SaisieRole {
            name,
            description,
            permissions,
            scopes,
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

/// Analyse le filtre serveur facultatif `?scope_type=<type>&scope_id=<uuid>`
/// de la liste des rôles ; `None` sans filtre.
fn filtre_portee(requete: &HashMap<String, String>) -> Result<Option<PorteeCible>, Vec<String>> {
    let scope_type = requete
        .get("scope_type")
        .map(|valeur| valeur.trim())
        .filter(|valeur| !valeur.is_empty());
    let scope_id = requete
        .get("scope_id")
        .map(|valeur| valeur.trim())
        .filter(|valeur| !valeur.is_empty());
    let Some(type_brut) = scope_type else {
        if scope_id.is_some() {
            return Err(vec![
                "scope_type : Le type de portée est obligatoire pour filtrer par identifiant."
                    .to_string(),
            ]);
        }
        return Ok(None);
    };
    let Some(scope_type) = TypePortee::parse(type_brut) else {
        return Err(vec![format!(
            "scope_type : Le type de portée « {type_brut} » est invalide (school, campus, \
             education_level, grade, section ou class)."
        )]);
    };
    let scope_id = match scope_id {
        None => None,
        Some(brut) => match Uuid::parse_str(brut) {
            Ok(id) => Some(id),
            Err(_) => {
                return Err(vec![
                    "scope_id : L'identifiant de portée n'est pas un identifiant valide."
                        .to_string(),
                ]);
            }
        },
    };
    Ok(Some(PorteeCible {
        scope_type,
        scope_id,
    }))
}

/// `GET /api/v1/roles/custom` — rôles personnalisés de l'établissement
/// (filtrage serveur facultatif par cible de portée).
pub async fn lister_roles_personnalises(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Query(requete): Query<HashMap<String, String>>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let filtre = match filtre_portee(&requete) {
        Ok(filtre) => filtre,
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
    let roles: Vec<RolePersonnalise> = roles
        .into_iter()
        .filter(|role| {
            filtre
                .as_ref()
                .is_none_or(|cible| portee_couvre_cible(&role.scopes, cible))
        })
        .collect();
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
    if let Err(reponse) = exiger_permission(
        &mut tx,
        &context,
        &session,
        PERMISSION_ROLE_CREATE,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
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

    let droits = match charger_droits_acteur(&mut tx, session.tenant_id, session.user_id).await {
        Ok(droits) => droits,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(ecart) = verifier_attribution(&droits, None, &saisie.permissions, &saisie.scopes) {
        return refuser_escalade(
            tx,
            &context,
            &session,
            None,
            &code,
            &saisie.name,
            &saisie.permissions,
            &saisie.scopes,
            &ecart,
            false,
        )
        .await;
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
    if let Err(err) = enregistrer_portees(&mut tx, session.tenant_id, role_id, &saisie.scopes).await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let metadata = json!({
        "code": code,
        "name": saisie.name,
        "permissions": saisie.permissions,
        "permission_count": saisie.permissions.len(),
        "scopes": portees_en_json(&saisie.scopes),
        "scope_count": saisie.scopes.len(),
    });
    let apres_creation = json!({
        "code": code,
        "name": saisie.name,
        "permissions": saisie.permissions,
        "scopes": portees_en_json(&saisie.scopes),
        "active": true,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        ACTION_CREATION,
        Some(role_id),
        None,
        Some(&apres_creation),
        &metadata,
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

    let version = payload.get("version").and_then(Value::as_i64);
    let mut saisie = valider_champs_role(&payload);
    if version.is_none() {
        let manque = "version : valeur manquante ou invalide.".to_string();
        saisie = Err(saisie.err().into_iter().flatten().chain([manque]).collect());
    }
    let saisie = match saisie {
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
    if let Err(reponse) = exiger_permission(
        &mut tx,
        &context,
        &session,
        PERMISSION_ROLE_UPDATE,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }

    let verrou: Result<Option<(String, String, i64)>, sqlx::Error> =
        sqlx::query_as("SELECT code, name, version FROM custom_roles WHERE id = $1 FOR UPDATE")
            .bind(role_id)
            .fetch_optional(&mut *tx)
            .await;
    let (code_actuel, nom_actuel) = match verrou {
        // Une autre personne a changé ce rôle depuis sa lecture : la sienne ne se perd pas.
        Ok(Some((_, _, actuelle))) if version != Some(actuelle) => {
            let _ = tx.rollback().await;
            return ErreurApi::version_perimee().into_response();
        }
        Ok(Some((code, nom, _))) => (code, nom),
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

    let droits = match charger_droits_acteur(&mut tx, session.tenant_id, session.user_id).await {
        Ok(droits) => droits,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(ecart) = verifier_attribution(&droits, None, &saisie.permissions, &saisie.scopes) {
        return refuser_escalade(
            tx,
            &context,
            &session,
            Some(role_id),
            &code_actuel,
            &saisie.name,
            &saisie.permissions,
            &saisie.scopes,
            &ecart,
            false,
        )
        .await;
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

    let anciennes_portees = match charger_portees(&mut tx, role_id).await {
        Ok(portees) => portees,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(ecart) = verifier_attribution(&droits, None, &anciennes, &anciennes_portees) {
        return refuser_escalade(
            tx,
            &context,
            &session,
            Some(role_id),
            &code_actuel,
            &nom_actuel,
            &anciennes,
            &anciennes_portees,
            &ecart,
            true,
        )
        .await;
    }
    if let Err(reponse) =
        confirmer_octroi(&state, &context, &headers, &session, &saisie.permissions)
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    let anciennes_portees_ensemble: BTreeSet<PorteeCible> =
        anciennes_portees.iter().copied().collect();
    let nouvelles_portees_ensemble: BTreeSet<PorteeCible> = saisie.scopes.iter().copied().collect();
    let portees_ajoutees: Vec<PorteeCible> = nouvelles_portees_ensemble
        .difference(&anciennes_portees_ensemble)
        .copied()
        .collect();
    let portees_retirees: Vec<PorteeCible> = anciennes_portees_ensemble
        .difference(&nouvelles_portees_ensemble)
        .copied()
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
    if let Err(err) = sqlx::query("DELETE FROM custom_role_scopes WHERE role_id = $1")
        .bind(role_id)
        .execute(&mut *tx)
        .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    if let Err(err) = enregistrer_portees(&mut tx, session.tenant_id, role_id, &saisie.scopes).await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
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
        "scopes": portees_en_json(&saisie.scopes),
        "scopes_added": portees_en_json(&portees_ajoutees),
        "scopes_removed": portees_en_json(&portees_retirees),
        "scope_count": saisie.scopes.len(),
    });
    let avant_modification = json!({
        "code": code_actuel,
        "name": nom_actuel,
        "permissions": anciennes,
        "scopes": portees_en_json(&anciennes_portees),
    });
    let apres_modification = json!({
        "code": code_actuel,
        "name": saisie.name,
        "permissions": saisie.permissions,
        "scopes": portees_en_json(&saisie.scopes),
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        ACTION_MODIFICATION,
        Some(role_id),
        Some(&avant_modification),
        Some(&apres_modification),
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    if !portees_ajoutees.is_empty() || !portees_retirees.is_empty() {
        let metadata_portee = json!({
            "code": code_actuel,
            "name": saisie.name,
            "previous_scopes": portees_en_json(&anciennes_portees),
            "scopes": portees_en_json(&saisie.scopes),
            "scopes_added": portees_en_json(&portees_ajoutees),
            "scopes_removed": portees_en_json(&portees_retirees),
            "scope_count": saisie.scopes.len(),
        });
        let avant_portee = json!({ "scopes": portees_en_json(&anciennes_portees) });
        let apres_portee = json!({ "scopes": portees_en_json(&saisie.scopes) });
        if let Err(err) = ecrire_audit(
            &mut tx,
            &contexte_audit,
            ACTION_MODIFICATION_PORTEE,
            Some(role_id),
            Some(&avant_portee),
            Some(&apres_portee),
            &metadata_portee,
        )
        .await
        {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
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
    let droits_changes = !(ajoutees.is_empty()
        && retirees.is_empty()
        && portees_ajoutees.is_empty()
        && portees_retirees.is_empty());
    if role.active
        && droits_changes
        && let Err(err) = role_modifie(
            &mut tx,
            session.tenant_id,
            session.user_id,
            role_id,
            &format!("Les droits du rôle « {} » ont été modifiés.", saisie.name),
        )
        .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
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
    if let Err(reponse) = exiger_permission(
        &mut tx,
        context,
        &session,
        PERMISSION_ROLE_UPDATE,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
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
        let (permissions, portees) = match charger_role(&mut tx, role_id).await {
            Ok(Some(role)) => (role.permissions, role.scopes),
            Ok(None) => {
                let _ = tx.rollback().await;
                return reponse_role_introuvable(context);
            }
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(context, &err);
            }
        };
        match ecart_sur_role(&mut tx, &session, &permissions, &portees).await {
            Ok(None) => {}
            Ok(Some(ecart)) => {
                return refuser_escalade(
                    tx,
                    context,
                    &session,
                    Some(role_id),
                    &code,
                    &name,
                    &permissions,
                    &portees,
                    &ecart,
                    true,
                )
                .await;
            }
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(context, &err);
            }
        }
        // Réactiver rend d'un coup ses droits à tous ceux qui portent le rôle.
        if actif
            && let Err(reponse) = confirmer_octroi(state, context, headers, &session, &permissions)
        {
            let _ = tx.rollback().await;
            return reponse;
        }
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
        let avant_activation = json!({ "active": etat_actuel });
        let apres_activation = json!({ "active": actif });
        let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
            session.tenant_id,
            Some(session.user_id),
            context,
        );
        if let Err(err) = ecrire_audit(
            &mut tx,
            &contexte_audit,
            action,
            Some(role_id),
            Some(&avant_activation),
            Some(&apres_activation),
            &metadata,
        )
        .await
        {
            let _ = tx.rollback().await;
            return erreur_interne(context, &err);
        }
        let corps = if actif {
            format!("Le rôle « {name} » est de nouveau actif : il vous rend ses droits.")
        } else {
            format!("Le rôle « {name} » est désactivé : il ne vous donne plus aucun droit.")
        };
        if let Err(err) =
            role_modifie(&mut tx, session.tenant_id, session.user_id, role_id, &corps).await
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
    if let Err(reponse) = exiger_permission(
        &mut tx,
        &context,
        &session,
        PERMISSION_ROLE_DELETE,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }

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

    let used_count = match compter_utilisations(&mut tx, Some(role_id)).await {
        Ok(mut utilisations) => utilisations.remove(&role_id).unwrap_or(0),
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
    let portees = match charger_portees(&mut tx, role_id).await {
        Ok(portees) => portees,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    match ecart_sur_role(&mut tx, &session, &permissions, &portees).await {
        Ok(None) => {}
        Ok(Some(ecart)) => {
            return refuser_escalade(
                tx,
                &context,
                &session,
                Some(role_id),
                &code,
                &name,
                &permissions,
                &portees,
                &ecart,
                true,
            )
            .await;
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let metadata = json!({
        "code": code,
        "name": name,
        "permissions": permissions,
        "scopes": portees_en_json(&portees),
        "scope_count": portees.len(),
        "was_used": used_count > 0,
        "used_count": used_count,
    });
    let avant_suppression = json!({
        "code": code,
        "name": name,
        "permissions": permissions,
        "scopes": portees_en_json(&portees),
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        ACTION_SUPPRESSION,
        Some(role_id),
        Some(&avant_suppression),
        None,
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    // Avant la suppression, qui efface aussi les attributions.
    if let Err(err) = role_modifie(
        &mut tx,
        session.tenant_id,
        session.user_id,
        role_id,
        &format!("Le rôle « {name} » est supprimé : il ne vous donne plus aucun droit."),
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
