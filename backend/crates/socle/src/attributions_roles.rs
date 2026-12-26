//! Attribution et retrait des rôles aux membres d'un établissement (US-03-06,
//! FR-IAM-003, FR-IAM-007, FR-IAM-009, BR-IAM-04, BR-IAM-06, BR-IAM-07,
//! UC-IAM-003, UX-IAM-06).
//!
//! Endpoints, tous en session authentifiée valide (`valider_bearer`) et
//! soumis à une permission du catalogue :
//! - `GET /api/v1/users/{user_id}/roles` (`user.read`) : rôles attribués au
//!   membre avec type, code, nom, portée effective, permissions, auteur et
//!   date d'attribution ;
//! - `POST /api/v1/users/{user_id}/roles` (`role.assign`) : attribue un rôle
//!   système (`role_code`) ou un rôle personnalisé actif (`custom_role_id`)
//!   dans une portée facultative (absent ou vide = portée Établissement) ;
//! - `PUT /api/v1/users/{user_id}/roles/{assignment_id}` (`role.assign`) :
//!   change la portée d'un rôle attribué sans le retirer (`version`, sinon `409
//!   VERSION_CONFLICT`) ;
//! - `DELETE /api/v1/users/{user_id}/roles/{assignment_id}` (`role.assign`) :
//!   retire une attribution, effective immédiatement — le jeton de session ne
//!   porte jamais de permissions, les droits sont relus en base à chaque
//!   requête par `charger_droits_acteur` (FR-IAM-009, BR-IAM-06).
//!
//! Règles vérifiées à l'attribution (UC-IAM-003) :
//! - cible membre de l'établissement courant et active (`404 USER_NOT_FOUND`
//!   pour un inconnu ou un membre d'un autre établissement, `409
//!   USER_STATE_INVALID` pour un membre non actif) ;
//! - rôle système existant ou rôle personnalisé du tenant (`404
//!   ROLE_NOT_FOUND`, `409 ROLE_INACTIVE` si le rôle personnalisé est
//!   désactivé, `409 ROLE_ALREADY_ASSIGNED` si le rôle est déjà attribué) ;
//! - applicabilité : un rôle système `secondary_only` est refusé (`422
//!   ROLE_NOT_APPLICABLE`) si l'établissement n'a pas le niveau `secondaire`
//!   activé, et `PROMOTEUR` si l'école s'est dite conventionnée ou publique
//!   (FR-IAM-007, BR-IAM-04) ; qui le porte déjà le garde ;
//! - portée choisie : le surveillant est affecté à des classes (PRD § 9.2). Sans
//!   portée, `422 SCOPE_REQUIRED` ; « toute l'école » se dit par la cible `school` ;
//! - cohérence de portée : la portée de l'attribution ne dépasse pas celle du
//!   rôle personnalisé (`422 VALIDATION_ERROR`) ;
//! - anti-escalade (FR-IAM-006, BR-IAM-07) : l'acteur ne peut attribuer que
//!   des permissions qu'un de ses rôles lui donne dans une portée au moins égale
//!   (`iam::escalade::verifier_attribution`), et le retrait suit la même règle ;
//!   le propriétaire peut tout attribuer et tout retirer ; un refus renvoie `403
//!   PRIVILEGE_ESCALATION` avec un message générique et est audité
//!   (`iam.privilege_escalation_refused`) ;
//! - identité confirmée à l'instant pour un rôle sensible (`401
//!   STEP_UP_REQUIRED`, architecture § 7.4, `confirmer_octroi`).
//!
//! Chaque attribution (`iam.role_assigned`), chaque changement de portée
//! (`iam.assignment_scope_updated`) et chaque retrait (`iam.role_removed`) est
//! audité (`resource_type = tenant_membership`) avec rôle, portée, cible (e-mail
//! masqué), auteur et date (FR-IAM-009).
//!
//! `charger_droits_acteur` (FR-IAM-003) résout les droits effectifs d'un
//! membre actif : propriétaire = les 91 permissions de tenant en portée
//! Établissement ; sinon union des rôles attribués (rôles système applicables
//! et rôles personnalisés actifs, portée de l'attribution restreinte par la
//! portée du rôle). La désactivation d'un rôle personnalisé, sa suppression
//! (cascade) ou le retrait d'une attribution prennent effet à la requête
//! suivante, sans attendre l'expiration du jeton.
//!
//! `DroitsActeur` réunit les permissions (ce que l'acteur peut faire) et les
//! garde aussi rôle par rôle, chacun avec sa portée (ce qu'il peut accorder ou
//! retirer) ; les données visibles viennent de `crate::perimetre`. Les rôles
//! attribués ne modifient pas `is_owner` : le propriétaire reste géré par
//! l'appartenance. Un membre non propriétaire dont le rôle est retiré perd
//! immédiatement ses permissions ; sa session reste valide jusqu'à son
//! expiration ou sa révocation (`user.session.revoke`).

use std::collections::{BTreeSet, HashMap};

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    DroitsActeur, EcartEscalade, PorteeCible, RoleDetenu, est_role_saas_reserve, est_role_systeme,
    octroi_sensible, portee_acteur_couvre_cible, portee_couvre_attribution, role_demande_portee,
    validate_role_code, verifier_attribution,
};
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use sqlx::PgConnection;
use tenant_db::TenantTx;
use uuid::Uuid;

use crate::alertes_compte::droits_modifies;
use crate::iam::{erreur_interne, est_violation_unique, masquer_email, reponse_erreur};
use crate::mfa::valider_jeton_step_up;
use crate::observability::RequestContext;
use crate::requete::{Acteur, Corps, ErreurApi, Operation, Resultat};
use crate::roles_personnalises::{
    PORTEE_ETABLISSEMENT, PORTEE_RESTREINTE, decoder_type_portee, portees_en_json, valider_portees,
};
use crate::session::{ContexteSession, valider_bearer};
use crate::state::AppState;
use crate::utilisateurs::{PERMISSION_USER_READ, acteur_detient, nom_du_membre};

/// Permission requise pour consulter les rôles système et personnalisés.
pub const PERMISSION_ROLE_READ: &str = "role.read";
/// Permission requise pour créer un rôle personnalisé.
pub const PERMISSION_ROLE_CREATE: &str = "role.create";
/// Permission requise pour modifier, activer ou désactiver un rôle.
pub const PERMISSION_ROLE_UPDATE: &str = "role.update";
/// Permission requise pour attribuer ou retirer un rôle à un membre.
pub const PERMISSION_ROLE_ASSIGN: &str = "role.assign";
/// Permission requise pour supprimer un rôle personnalisé.
pub const PERMISSION_ROLE_DELETE: &str = "role.delete";

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour gérer les rôles de cet établissement.";
const MESSAGE_UTILISATEUR_INTROUVABLE: &str =
    "Cet utilisateur est introuvable dans cet établissement.";
const MESSAGE_UTILISATEUR_NON_ACTIF: &str =
    "Un rôle ne peut être attribué qu'à un membre actif de l'établissement.";
const MESSAGE_ROLE_INTROUVABLE: &str = "Le rôle demandé est introuvable dans cet établissement.";
const MESSAGE_ROLE_INACTIF: &str =
    "Ce rôle personnalisé est désactivé et ne peut pas être attribué.";
const MESSAGE_ROLE_NON_APPLICABLE: &str =
    "Ce rôle est réservé au secondaire, or l'établissement n'a pas de niveau secondaire activé.";
const MESSAGE_ROLE_PRIVE: &str =
    "Le rôle de promoteur n'existe que dans une école privée, et celle-ci ne l'est pas.";
const MESSAGE_PORTEE_REQUISE: &str =
    "Dites où vaut ce rôle : les classes suivies, un niveau, un campus, ou toute l'école.";
const MESSAGE_PORTEE_DEPASSEE: &str = "La portée demandée dépasse celle du rôle personnalisé.";
const MESSAGE_ROLE_DEJA_ATTRIBUE: &str = "Ce rôle est déjà attribué à ce membre.";
const MESSAGE_ATTRIBUTION_INTROUVABLE: &str =
    "Cette attribution de rôle est introuvable dans cet établissement.";
const MESSAGE_VALIDATION: &str = "Les données de l'attribution de rôle sont invalides.";
const MESSAGE_RETRAIT_REFUSE: &str = "Vous ne pouvez retirer qu'un rôle dont vous détenez tous les droits, dans une portée au moins \
     égale.";
const MESSAGE_ESCALADE: &str =
    "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.";

const ACTION_ATTRIBUTION: &str = crate::audit_matrice::ACTION_ROLE_ASSIGNED;
const ACTION_RETRAIT: &str = crate::audit_matrice::ACTION_ROLE_REMOVED;
const ACTION_PORTEE_CHANGEE: &str = crate::audit_matrice::ACTION_ASSIGNMENT_SCOPE_UPDATED;
const ACTION_ESCALADE_REFUSEE: &str = crate::audit_matrice::ACTION_PRIVILEGE_ESCALATION_REFUSED;

/// Ligne d'attribution listée pour un membre : `(id, role_kind, role_code,
/// custom_role_id, assigned_at, assigned_by, nom de l'auteur, version)`.
type LigneAttribution = (
    Uuid,
    String,
    Option<String>,
    Option<Uuid>,
    String,
    Uuid,
    Option<String>,
    i64,
);

/// Ligne d'attribution verrouillée avant retrait : `(role_kind, role_code,
/// custom_role_id, assigned_by, assigned_at)`.
type LigneAttributionRetiree = (String, Option<String>, Option<Uuid>, Uuid, String);

/// Entrée du catalogue des rôles système : nom, réservation au secondaire et
/// permissions.
pub struct RoleSystemeCatalogue {
    pub name: String,
    pub secondary_only: bool,
    pub permissions: Vec<String>,
}

/// Rôle personnalisé résumé pour la résolution des droits et l'affichage des
/// attributions.
struct RolePersonnaliseResume {
    code: String,
    name: String,
    active: bool,
    permissions: Vec<String>,
    portees: Vec<PorteeCible>,
}

/// Rôle de tenant résolu pour une attribution ou une invitation.
pub enum RoleResolu {
    Systeme {
        code: String,
        name: String,
        secondary_only: bool,
        permissions: Vec<String>,
    },
    Personnalise {
        id: Uuid,
        code: String,
        name: String,
        active: bool,
        permissions: Vec<String>,
        portees: Vec<PorteeCible>,
    },
}

impl RoleResolu {
    pub fn code(&self) -> &str {
        match self {
            RoleResolu::Systeme { code, .. } | RoleResolu::Personnalise { code, .. } => code,
        }
    }

    /// Code du rôle système, absent pour un rôle personnalisé.
    pub fn code_systeme(&self) -> Option<&str> {
        match self {
            RoleResolu::Systeme { code, .. } => Some(code),
            RoleResolu::Personnalise { .. } => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            RoleResolu::Systeme { name, .. } | RoleResolu::Personnalise { name, .. } => name,
        }
    }

    pub fn permissions(&self) -> &[String] {
        match self {
            RoleResolu::Systeme { permissions, .. }
            | RoleResolu::Personnalise { permissions, .. } => permissions,
        }
    }

    /// Seuls les rôles système peuvent être réservés au secondaire.
    pub fn secondaire_only(&self) -> bool {
        match self {
            RoleResolu::Systeme { secondary_only, .. } => *secondary_only,
            RoleResolu::Personnalise { .. } => false,
        }
    }

    /// Un rôle système est toujours actif ; un rôle personnalisé peut être
    /// désactivé (il ne peut alors plus être attribué ni accorder de droits).
    pub fn est_actif(&self) -> bool {
        match self {
            RoleResolu::Systeme { .. } => true,
            RoleResolu::Personnalise { active, .. } => *active,
        }
    }

    /// Portée déclarée sur le rôle : vide (Établissement) pour un rôle
    /// système, portées du rôle pour un rôle personnalisé.
    pub fn portees_role(&self) -> &[PorteeCible] {
        match self {
            RoleResolu::Systeme { .. } => &[],
            RoleResolu::Personnalise { portees, .. } => portees,
        }
    }

    pub fn custom_role_id(&self) -> Option<Uuid> {
        match self {
            RoleResolu::Systeme { .. } => None,
            RoleResolu::Personnalise { id, .. } => Some(*id),
        }
    }
}

/// Membre ciblé par une opération d'attribution.
struct MembreCible {
    membership_id: Uuid,
    email: String,
    statut: String,
    est_proprietaire: bool,
}

/// Rôle demandé par une attribution : code de rôle système ou identifiant de
/// rôle personnalisé.
enum RoleDemande {
    Systeme(String),
    Personnalise(Uuid),
}

/// Saisie validée d'une attribution de rôle.
struct SaisieAttribution {
    role: RoleDemande,
    scopes: Vec<PorteeCible>,
}

/// Charge le catalogue des rôles système (nom, `secondary_only`,
/// permissions), indexé par code.
pub async fn charger_catalogue_roles_systeme(
    conn: &mut PgConnection,
) -> Result<HashMap<String, RoleSystemeCatalogue>, sqlx::Error> {
    let lignes: Vec<(String, String, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT role_code, role_name, role_description, secondary_only, permission_code
         FROM iam_lister_roles_systeme()",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut catalogue: HashMap<String, RoleSystemeCatalogue> = HashMap::new();
    for (role_code, role_name, _description, secondary_only, permission_code) in lignes {
        let entree = catalogue
            .entry(role_code)
            .or_insert_with(|| RoleSystemeCatalogue {
                name: role_name,
                secondary_only,
                permissions: Vec::new(),
            });
        if let Some(permission) = permission_code {
            entree.permissions.push(permission);
        }
    }
    Ok(catalogue)
}

/// Charge les rôles personnalisés du tenant courant avec permissions et
/// portées, indexés par identifiant.
async fn charger_roles_personnalises_resumes(
    conn: &mut PgConnection,
) -> Result<HashMap<Uuid, RolePersonnaliseResume>, sqlx::Error> {
    let lignes: Vec<(Uuid, String, String, bool)> =
        sqlx::query_as("SELECT id, code, name, active FROM custom_roles ORDER BY code")
            .fetch_all(&mut *conn)
            .await?;
    let permissions: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT role_id, permission_code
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

    let mut perms_par_role: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (role_id, permission_code) in permissions {
        perms_par_role
            .entry(role_id)
            .or_default()
            .push(permission_code);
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
        .map(|(id, code, name, active)| {
            let permissions = perms_par_role.remove(&id).unwrap_or_default();
            let portees = portees_par_role.remove(&id).unwrap_or_default();
            (
                id,
                RolePersonnaliseResume {
                    code,
                    name,
                    active,
                    permissions,
                    portees,
                },
            )
        })
        .collect())
}

async fn completer_role_personnalise(
    conn: &mut PgConnection,
    id: Uuid,
    code: String,
    name: String,
    active: bool,
) -> Result<RoleResolu, sqlx::Error> {
    let permissions: Vec<String> = sqlx::query_scalar(
        "SELECT permission_code
         FROM custom_role_permissions
         WHERE role_id = $1
         ORDER BY permission_code",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let lignes: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT scope_type, scope_id
         FROM custom_role_scopes
         WHERE role_id = $1",
    )
    .bind(id)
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
    Ok(RoleResolu::Personnalise {
        id,
        code,
        name,
        active,
        permissions,
        portees,
    })
}

/// Résout un rôle par code : rôle système du catalogue de plateforme s'il
/// existe, sinon rôle personnalisé du tenant courant (RLS).
pub async fn resoudre_role_par_code(
    conn: &mut PgConnection,
    code: &str,
) -> Result<Option<RoleResolu>, sqlx::Error> {
    if est_role_systeme(code) {
        let catalogue = charger_catalogue_roles_systeme(&mut *conn).await?;
        return Ok(catalogue.get(code).map(|role| RoleResolu::Systeme {
            code: code.to_string(),
            name: role.name.clone(),
            secondary_only: role.secondary_only,
            permissions: role.permissions.clone(),
        }));
    }
    let ligne: Option<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT id, code, name, active
         FROM custom_roles
         WHERE code = $1",
    )
    .bind(code)
    .fetch_optional(&mut *conn)
    .await?;
    match ligne {
        Some((id, code, name, active)) => Ok(Some(
            completer_role_personnalise(&mut *conn, id, code, name, active).await?,
        )),
        None => Ok(None),
    }
}

/// Résout un rôle personnalisé du tenant courant par identifiant (RLS).
pub async fn resoudre_role_par_id(
    conn: &mut PgConnection,
    custom_role_id: Uuid,
) -> Result<Option<RoleResolu>, sqlx::Error> {
    let ligne: Option<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT id, code, name, active
         FROM custom_roles
         WHERE id = $1",
    )
    .bind(custom_role_id)
    .fetch_optional(&mut *conn)
    .await?;
    match ligne {
        Some((id, code, name, active)) => Ok(Some(
            completer_role_personnalise(&mut *conn, id, code, name, active).await?,
        )),
        None => Ok(None),
    }
}

/// Ce qui décide des rôles fournis qu'une école peut donner (FR-IAM-007).
pub struct RegimeEcole {
    /// Niveau `secondaire` activé.
    pub secondaire: bool,
    /// `private`, `subsidized` ou `public` ; absent tant que l'école ne l'a pas dit.
    pub statut: Option<String>,
}

impl RegimeEcole {
    pub async fn charger(conn: &mut PgConnection, tenant_id: Uuid) -> Result<Self, sqlx::Error> {
        let (secondaire, statut) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM tenant_education_levels
                             WHERE tenant_id = $1 AND level_code = 'secondaire'),
                    (SELECT ownership FROM schools WHERE tenant_id = $1)",
        )
        .bind(tenant_id)
        .fetch_one(conn)
        .await?;
        Ok(Self { secondaire, statut })
    }

    /// Pourquoi ce rôle fourni ne se donne pas ici ; `None` s'il s'y donne. Une école qui
    /// n'a pas dit son statut garde tous ses rôles.
    pub fn refus(&self, code: &str, secondaire_only: bool) -> Option<&'static str> {
        if secondaire_only && !self.secondaire {
            return Some(MESSAGE_ROLE_NON_APPLICABLE);
        }
        let privee = self
            .statut
            .as_deref()
            .is_none_or(|statut| statut == "private");
        (code == "PROMOTEUR" && !privee).then_some(MESSAGE_ROLE_PRIVE)
    }
}

/// Règle d'un rôle qui ne dépend pas de qui le donne.
pub struct RefusRole {
    pub statut: StatusCode,
    pub code: &'static str,
    /// Champ de la saisie à corriger.
    pub champ: &'static str,
    pub message: &'static str,
}

/// Rôle désactivé, ou qui n'existe pas dans une école comme celle-ci.
pub fn refus_du_role(role: &RoleResolu, regime: &RegimeEcole) -> Option<RefusRole> {
    if !role.est_actif() {
        return Some(RefusRole {
            statut: StatusCode::CONFLICT,
            code: "ROLE_INACTIVE",
            champ: "role_code",
            message: MESSAGE_ROLE_INACTIF,
        });
    }
    let message = regime.refus(role.code_systeme()?, role.secondaire_only())?;
    Some(RefusRole {
        statut: StatusCode::UNPROCESSABLE_ENTITY,
        code: "ROLE_NOT_APPLICABLE",
        champ: "role_code",
        message,
    })
}

/// Portée oubliée, ou plus large que celle du rôle.
pub fn refus_de_portee(role: &RoleResolu, portees: &[PorteeCible]) -> Option<RefusRole> {
    let refus = |code, message| {
        Some(RefusRole {
            statut: StatusCode::UNPROCESSABLE_ENTITY,
            code,
            champ: "scopes",
            message,
        })
    };
    if portees.is_empty() {
        return if role.code_systeme().is_some_and(role_demande_portee) {
            refus("SCOPE_REQUIRED", MESSAGE_PORTEE_REQUISE)
        } else {
            None
        };
    }
    if portee_couvre_attribution(role.portees_role(), portees) {
        None
    } else {
        refus("VALIDATION_ERROR", MESSAGE_PORTEE_DEPASSEE)
    }
}

/// Indique si l'établissement a le niveau `secondaire` activé (FR-IAM-007,
/// BR-IAM-04). Sans ligne, les rôles `secondary_only` sont refusés.
pub async fn tenant_a_secondaire(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM tenant_education_levels
             WHERE tenant_id = $1 AND level_code = 'secondaire'
         )",
    )
    .bind(tenant_id)
    .fetch_one(&mut *conn)
    .await
}

/// Portée effective d'une attribution : la portée choisie à l'attribution,
/// restreinte par celle déclarée sur le rôle personnalisé. `None` lorsque
/// l'intersection est vide (l'attribution ne couvre alors aucune cible).
pub fn portees_effectives(
    portees_role: &[PorteeCible],
    portees_attribution: &[PorteeCible],
) -> Option<Vec<PorteeCible>> {
    match (portees_role.is_empty(), portees_attribution.is_empty()) {
        (true, true) => Some(Vec::new()),
        (true, false) => Some(portees_attribution.to_vec()),
        (false, true) => Some(portees_role.to_vec()),
        (false, false) => {
            let mut portees: Vec<PorteeCible> = portees_attribution
                .iter()
                .filter(|cible| portee_acteur_couvre_cible(portees_role, cible))
                .copied()
                .collect();
            portees.sort();
            portees.dedup();
            if portees.is_empty() {
                None
            } else {
                Some(portees)
            }
        }
    }
}

/// Charge les droits effectifs d'un acteur dans l'établissement courant
/// (US-03-04, US-03-06, FR-IAM-003, FR-IAM-009).
///
/// - propriétaire (`is_owner = true`, équivalent au rôle système PROMOTEUR) :
///   les 91 permissions de tenant en portée Établissement ;
/// - autre membre actif : union des rôles attribués — rôles système
///   applicables (un rôle `secondary_only` ne compte que si le niveau
///   `secondaire` est activé) et rôles personnalisés actifs — avec leurs
///   portées effectives ;
/// - appelant sans appartenance active : aucun droit.
///
/// Les droits sont relus en base à chaque requête : un retrait, une
/// désactivation ou une suppression de rôle prend effet immédiatement, sans
/// attendre l'expiration du jeton de session.
pub async fn charger_droits_acteur(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<DroitsActeur, sqlx::Error> {
    let appartenance: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, is_owner
         FROM tenant_memberships
         WHERE tenant_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((membership_id, est_proprietaire)) = appartenance else {
        return Ok(DroitsActeur::default());
    };
    if est_proprietaire {
        let permissions: BTreeSet<String> =
            sqlx::query_scalar("SELECT code FROM iam_lister_permissions_tenant()")
                .fetch_all(&mut *conn)
                .await?
                .into_iter()
                .collect();
        return Ok(DroitsActeur::depuis_roles(vec![RoleDetenu {
            role_systeme: None,
            permissions,
            portees: Vec::new(),
        }]));
    }

    let attributions = charger_attributions_effectives(conn, tenant_id, membership_id).await?;
    let roles = attributions
        .into_iter()
        .map(|attribution| RoleDetenu {
            role_systeme: attribution.role_systeme,
            permissions: attribution.permissions.into_iter().collect(),
            portees: attribution.portees,
        })
        .collect();
    Ok(DroitsActeur::depuis_roles(roles))
}

/// Rôle attribué, applicable et actif, avec sa portée effective (vide = tout
/// l'établissement).
pub struct AttributionEffective {
    /// Code du rôle système, absent pour un rôle personnalisé.
    pub role_systeme: Option<String>,
    pub permissions: Vec<String>,
    pub portees: Vec<PorteeCible>,
}

/// Attributions effectives d'un membre non propriétaire : source commune des
/// droits (`charger_droits_acteur`) et du périmètre de données
/// (`crate::perimetre`).
pub async fn charger_attributions_effectives(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    membership_id: Uuid,
) -> Result<Vec<AttributionEffective>, sqlx::Error> {
    let attributions: Vec<(Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, role_kind, role_code, custom_role_id
         FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2
         ORDER BY assigned_at, id",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .fetch_all(&mut *conn)
    .await?;
    if attributions.is_empty() {
        return Ok(Vec::new());
    }

    let portees_lignes: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT s.assignment_id, s.scope_type, s.scope_id
         FROM membership_role_scopes s
         JOIN membership_role_assignments a
           ON a.tenant_id = s.tenant_id AND a.id = s.assignment_id
         WHERE a.tenant_id = $1 AND a.membership_id = $2
         ORDER BY s.assignment_id, s.scope_type, s.scope_id NULLS FIRST",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut portees_par_attribution: HashMap<Uuid, Vec<PorteeCible>> = HashMap::new();
    for (assignment_id, scope_type, scope_id) in portees_lignes {
        portees_par_attribution
            .entry(assignment_id)
            .or_default()
            .push(PorteeCible {
                scope_type: decoder_type_portee(&scope_type)?,
                scope_id,
            });
    }
    for portees in portees_par_attribution.values_mut() {
        portees.sort();
    }

    let catalogue = charger_catalogue_roles_systeme(&mut *conn).await?;
    let roles_perso: HashMap<Uuid, RolePersonnaliseResume> =
        charger_roles_personnalises_resumes(&mut *conn).await?;
    let secondaire = tenant_a_secondaire(&mut *conn, tenant_id).await?;

    let mut effectives = Vec::with_capacity(attributions.len());
    for (assignment_id, role_kind, role_code, custom_role_id) in attributions {
        let portees_attribution = portees_par_attribution
            .get(&assignment_id)
            .cloned()
            .unwrap_or_default();
        let (role_permissions, portees_role): (&[String], &[PorteeCible]) = match role_kind.as_str()
        {
            "system" => {
                let Some(code) = role_code.as_deref() else {
                    continue;
                };
                let Some(role) = catalogue.get(code) else {
                    continue;
                };
                if role.secondary_only && !secondaire {
                    continue;
                }
                (&role.permissions, &[])
            }
            "custom" => {
                let Some(role_id) = custom_role_id else {
                    continue;
                };
                let Some(role) = roles_perso.get(&role_id) else {
                    continue;
                };
                if !role.active {
                    continue;
                }
                (&role.permissions, &role.portees)
            }
            _ => continue,
        };
        let Some(portees) = portees_effectives(portees_role, &portees_attribution) else {
            continue;
        };
        effectives.push(AttributionEffective {
            role_systeme: role_code,
            permissions: role_permissions.to_vec(),
            portees,
        });
    }
    Ok(effectives)
}

/// Vérifie qu'un acteur détient une permission, sinon renvoie `403 FORBIDDEN`.
pub async fn exiger_permission(
    conn: &mut PgConnection,
    context: &RequestContext,
    session: &ContexteSession,
    permission: &str,
    message_refus: &'static str,
) -> Result<(), Response> {
    match acteur_detient(conn, session, permission).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(reponse_erreur(
            context,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            message_refus,
            vec![],
        )),
        Err(err) => Err(erreur_interne(context, &err)),
    }
}

/// Comme [`exiger_permission`], pour une donnée commune à tout l'établissement.
pub async fn exiger_permission_partout(
    conn: &mut PgConnection,
    context: &RequestContext,
    session: &ContexteSession,
    permission: &str,
    message_refus: &'static str,
) -> Result<(), Response> {
    match crate::utilisateurs::acteur_detient_partout(conn, session, permission).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(reponse_erreur(
            context,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            message_refus,
            vec![],
        )),
        Err(err) => Err(erreur_interne(context, &err)),
    }
}

/// Identité à confirmer avant de donner des permissions sensibles (architecture
/// § 7.4). À appeler après l'anti-escalade et avant toute écriture : un refus ne
/// laisse rien derrière lui.
pub fn confirmer_octroi(
    state: &AppState,
    context: &RequestContext,
    headers: &HeaderMap,
    session: &ContexteSession,
    permissions: &[String],
) -> Result<(), Response> {
    if octroi_sensible(permissions) {
        valider_jeton_step_up(state, context, headers, session)?;
    }
    Ok(())
}

fn reponse_utilisateur_introuvable(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::NOT_FOUND,
        "USER_NOT_FOUND",
        MESSAGE_UTILISATEUR_INTROUVABLE,
        vec![],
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

fn reponse_refus_role(context: &RequestContext, refus: &RefusRole) -> Response {
    let details = match refus.champ {
        "scopes" => vec![format!("scopes : {}", refus.message)],
        _ => vec![],
    };
    reponse_erreur(context, refus.statut, refus.code, refus.message, details)
}

fn reponse_attribution_introuvable(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::NOT_FOUND,
        "ASSIGNMENT_NOT_FOUND",
        MESSAGE_ATTRIBUTION_INTROUVABLE,
        vec![],
    )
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

fn parser_identifiant(brut: &str) -> Option<Uuid> {
    Uuid::parse_str(brut.trim()).ok()
}

#[allow(clippy::too_many_arguments)]
async fn ecrire_audit(
    conn: &mut PgConnection,
    contexte: &crate::journal_audit::ContexteAudit<'_>,
    action: &str,
    membership_id: Uuid,
    avant: Option<&Value>,
    apres: Option<&Value>,
    metadata: &Value,
) -> Result<(), sqlx::Error> {
    crate::journal_audit::ecrire_evenement(
        conn,
        contexte,
        crate::journal_audit::EntreeAudit {
            action,
            ressource_type: "tenant_membership",
            ressource_id: Some(membership_id),
            avant,
            apres,
            metadata,
        },
    )
    .await
}

async fn charger_membre(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<Option<MembreCible>, sqlx::Error> {
    let ligne: Option<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT membership_id, email, statut, est_proprietaire
         FROM iam_lire_membre($1, $2)",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(ligne.map(
        |(membership_id, email, statut, est_proprietaire)| MembreCible {
            membership_id,
            email,
            statut,
            est_proprietaire,
        },
    ))
}

/// Valide la saisie d'attribution : exactement un rôle (`role_code` système
/// ou `custom_role_id` personnalisé) et une portée facultative (absent ou vide
/// = portée Établissement).
fn extraire_saisie_attribution(payload: &Value) -> Result<SaisieAttribution, Vec<String>> {
    let mut details = Vec::new();
    let role_code = match payload.get("role_code") {
        None | Some(Value::Null) => None,
        Some(Value::String(brut)) => {
            let code = brut.trim();
            if code.is_empty() {
                None
            } else {
                Some(code.to_string())
            }
        }
        Some(_) => {
            details.push("role_code : Le code de rôle doit être une chaîne de caractères.".into());
            None
        }
    };
    let custom_role_id = match payload.get("custom_role_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(brut)) => {
            let brut = brut.trim();
            if brut.is_empty() {
                None
            } else {
                match Uuid::parse_str(brut) {
                    Ok(id) => Some(id),
                    Err(_) => {
                        details.push(
                            "custom_role_id : L'identifiant du rôle personnalisé n'est pas un \
                             identifiant valide."
                                .into(),
                        );
                        None
                    }
                }
            }
        }
        Some(_) => {
            details.push(
                "custom_role_id : L'identifiant du rôle personnalisé n'est pas un identifiant \
                 valide."
                    .into(),
            );
            None
        }
    };
    if let Some(code) = &role_code {
        if est_role_saas_reserve(code) {
            details.push("role_code : Ce code de rôle est réservé à la plateforme SaaS.".into());
        } else if !validate_role_code(code) {
            details.push(
                "role_code : Le code de rôle est invalide (majuscules, chiffres et underscore, \
                 2 à 64 caractères)."
                    .into(),
            );
        }
    }
    let scopes = valider_portees(payload, &mut details);
    if !details.is_empty() {
        return Err(details);
    }
    match (role_code, custom_role_id) {
        (Some(code), None) => Ok(SaisieAttribution {
            role: RoleDemande::Systeme(code),
            scopes,
        }),
        (None, Some(id)) => Ok(SaisieAttribution {
            role: RoleDemande::Personnalise(id),
            scopes,
        }),
        (Some(_), Some(_)) => Err(vec![
            "role : Fournissez soit role_code, soit custom_role_id, pas les deux.".to_string(),
        ]),
        (None, None) => Err(vec![
            "role : Indiquez soit un code de rôle système (role_code), soit un identifiant de \
             rôle personnalisé (custom_role_id)."
                .to_string(),
        ]),
    }
}

fn descripteur_role(role: &RoleResolu) -> (&'static str, Option<String>, Option<Uuid>) {
    match role {
        RoleResolu::Systeme { code, .. } => ("system", Some(code.clone()), None),
        RoleResolu::Personnalise { id, .. } => ("custom", None, Some(*id)),
    }
}

/// Refuse une attribution supérieure aux droits de l'acteur (FR-IAM-006) :
/// audit `iam.privilege_escalation_refused` puis `403 PRIVILEGE_ESCALATION`
/// générique. À l'attribution, seuls les champs en cause sont signalés ; un
/// retrait n'a pas de champ. Les droits détenus ne sont jamais détaillés.
#[allow(clippy::too_many_arguments)]
async fn refuser_escalade(
    mut tx: TenantTx<'_>,
    context: &RequestContext,
    session: &ContexteSession,
    membre: &MembreCible,
    cible_user_id: Uuid,
    role: &RoleResolu,
    portees: &[PorteeCible],
    ecart: &EcartEscalade,
    retrait: bool,
) -> Response {
    let operation = if retrait { "remove" } else { "assign" };
    if let Err(err) = auditer_escalade(
        &mut tx,
        context,
        session,
        membre,
        cible_user_id,
        role,
        portees,
        ecart,
        operation,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(context, &err);
    }
    if let Err(err) = tx.commit().await {
        return erreur_interne(context, &err);
    }
    if retrait {
        return reponse_erreur(
            context,
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
            MESSAGE_RETRAIT_REFUSE,
            vec![],
        );
    }
    reponse_erreur(
        context,
        StatusCode::FORBIDDEN,
        "PRIVILEGE_ESCALATION",
        MESSAGE_ESCALADE,
        details_escalade(ecart),
    )
}

/// Champs en cause d'un refus d'escalade, sans détailler les droits détenus.
fn details_escalade(ecart: &EcartEscalade) -> Vec<String> {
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
    details
}

#[allow(clippy::too_many_arguments)]
async fn auditer_escalade(
    conn: &mut PgConnection,
    context: &RequestContext,
    session: &ContexteSession,
    membre: &MembreCible,
    cible_user_id: Uuid,
    role: &RoleResolu,
    portees: &[PorteeCible],
    ecart: &EcartEscalade,
    operation: &str,
) -> Result<(), sqlx::Error> {
    let (role_kind, _role_code_colonne, custom_role_id) = descripteur_role(role);
    let metadata = json!({
        "operation": operation,
        "user_id": cible_user_id,
        "email_masked": masquer_email(&membre.email),
        "role_kind": role_kind,
        "role_code": role.code(),
        "role_name": role.name(),
        "custom_role_id": custom_role_id,
        "permissions": role.permissions(),
        "permissions_not_held": ecart.permissions_manquantes,
        "scopes": portees_en_json(portees),
        "scope_exceeded": ecart.portee_depassee,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        context,
    );
    ecrire_audit(
        conn,
        &contexte_audit,
        ACTION_ESCALADE_REFUSEE,
        membre.membership_id,
        None,
        None,
        &metadata,
    )
    .await
}

/// `GET /api/v1/users/{user_id}/roles` — rôles attribués au membre.
pub async fn lister_roles_membre(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(cible_user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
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
        PERMISSION_USER_READ,
        "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.",
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    let membre = match charger_membre(&mut tx, session.tenant_id, cible_user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_utilisateur_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let roles = match attributions_en_json(&mut tx, session.tenant_id, membre.membership_id).await {
        Ok(roles) => roles,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (
        StatusCode::OK,
        Json(json!({
            "user_id": cible_user_id,
            "membership_id": membre.membership_id,
            "is_owner": membre.est_proprietaire,
            "roles": roles,
        })),
    )
        .into_response()
}

/// Rôles attribués à une appartenance, dans l'ordre où ils l'ont été : portée
/// effective, auteur par son nom et version de l'attribution.
pub async fn attributions_en_json(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    membership_id: Uuid,
) -> Result<Vec<Value>, sqlx::Error> {
    let attributions: Vec<LigneAttribution> = sqlx::query_as(concat!(
        "SELECT a.id, a.role_kind, a.role_code, a.custom_role_id,
                to_char(a.assigned_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                a.assigned_by,
                (SELECT coalesce(",
        nom_du_membre!(),
        ", m.email)
                   FROM iam_lire_membre($1, a.assigned_by) m
                   LEFT JOIN persons p ON p.tenant_id = $1 AND p.user_id = m.user_id),
                a.version
         FROM membership_role_assignments a
         WHERE a.tenant_id = $1 AND a.membership_id = $2
         ORDER BY a.assigned_at, a.id"
    ))
    .bind(tenant_id)
    .bind(membership_id)
    .fetch_all(&mut *conn)
    .await?;
    let portees_lignes: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT s.assignment_id, s.scope_type, s.scope_id
         FROM membership_role_scopes s
         JOIN membership_role_assignments a
           ON a.tenant_id = s.tenant_id AND a.id = s.assignment_id
         WHERE s.tenant_id = $1 AND a.membership_id = $2
         ORDER BY s.assignment_id, s.scope_type, s.scope_id NULLS FIRST",
    )
    .bind(tenant_id)
    .bind(membership_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut portees_par_attribution: HashMap<Uuid, Vec<PorteeCible>> = HashMap::new();
    for (assignment_id, scope_type, scope_id) in portees_lignes {
        portees_par_attribution
            .entry(assignment_id)
            .or_default()
            .push(PorteeCible {
                scope_type: decoder_type_portee(&scope_type)?,
                scope_id,
            });
    }
    let catalogue = charger_catalogue_roles_systeme(&mut *conn).await?;
    let roles_perso = charger_roles_personnalises_resumes(&mut *conn).await?;

    let mut roles_json = Vec::with_capacity(attributions.len());
    for (
        assignment_id,
        role_kind,
        role_code,
        custom_role_id,
        assigned_at,
        assigned_by,
        assigned_by_name,
        version,
    ) in attributions
    {
        let portees_attribution = portees_par_attribution
            .remove(&assignment_id)
            .unwrap_or_default();
        let (code, name, secondary_only, active, permissions, portees_role) =
            match (role_code, custom_role_id) {
                (Some(code), _) => {
                    let Some(role) = catalogue.get(&code) else {
                        continue;
                    };
                    (
                        code,
                        role.name.as_str(),
                        role.secondary_only,
                        true,
                        &role.permissions,
                        &[][..],
                    )
                }
                (None, Some(role_id)) => {
                    let Some(role) = roles_perso.get(&role_id) else {
                        continue;
                    };
                    (
                        role.code.clone(),
                        role.name.as_str(),
                        false,
                        role.active,
                        &role.permissions,
                        role.portees.as_slice(),
                    )
                }
                (None, None) => continue,
            };
        let effectives = portees_effectives(portees_role, &portees_attribution);
        let scope = match &effectives {
            Some(portees) if portees.is_empty() => PORTEE_ETABLISSEMENT,
            _ => PORTEE_RESTREINTE,
        };
        roles_json.push(json!({
            "id": assignment_id,
            "kind": role_kind,
            "role_code": code,
            "role_name": name,
            "custom_role_id": custom_role_id,
            "secondary_only": secondary_only,
            "active": active,
            "scope": scope,
            "scopes": portees_en_json(&effectives.unwrap_or_default()),
            "permissions": permissions,
            "assigned_by": assigned_by,
            "assigned_by_name": assigned_by_name,
            "assigned_at": assigned_at,
            "version": version,
        }));
    }
    Ok(roles_json)
}

/// Une attribution parmi celles d'un membre.
async fn attribution_en_json(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    membership_id: Uuid,
    assignment_id: Uuid,
) -> Result<Value, sqlx::Error> {
    attributions_en_json(conn, tenant_id, membership_id)
        .await?
        .into_iter()
        .find(|attribution| attribution["id"] == json!(assignment_id))
        .ok_or(sqlx::Error::RowNotFound)
}

/// `POST /api/v1/users/{user_id}/roles` — attribuer un rôle à un membre.
pub async fn attribuer_role_membre(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(cible_user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };
    let saisie = match extraire_saisie_attribution(&payload) {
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
        PERMISSION_ROLE_ASSIGN,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    let membre = match charger_membre(&mut tx, session.tenant_id, cible_user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_utilisateur_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if membre.statut != "active" {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::CONFLICT,
            "USER_STATE_INVALID",
            MESSAGE_UTILISATEUR_NON_ACTIF,
            vec![],
        );
    }

    let role = match &saisie.role {
        RoleDemande::Systeme(code) => match resoudre_role_par_code(&mut tx, code).await {
            Ok(role) => role,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        },
        RoleDemande::Personnalise(id) => match resoudre_role_par_id(&mut tx, *id).await {
            Ok(role) => role,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        },
    };
    let Some(role) = role else {
        let _ = tx.rollback().await;
        return reponse_role_introuvable(&context);
    };
    let regime = match RegimeEcole::charger(&mut tx, session.tenant_id).await {
        Ok(regime) => regime,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Some(refus) =
        refus_du_role(&role, &regime).or_else(|| refus_de_portee(&role, &saisie.scopes))
    {
        let _ = tx.rollback().await;
        return reponse_refus_role(&context, &refus);
    }
    let portees_role = role.portees_role().to_vec();
    if !portee_couvre_attribution(&portees_role, &saisie.scopes) {
        let _ = tx.rollback().await;
        return reponse_donnees_invalides(
            &context,
            vec![format!("scopes : {MESSAGE_PORTEE_DEPASSEE}")],
        );
    }
    let Some(portees_retenues) = portees_effectives(&portees_role, &saisie.scopes) else {
        let _ = tx.rollback().await;
        return reponse_donnees_invalides(
            &context,
            vec!["scopes : La portée demandée ne correspond à aucune cible du rôle.".to_string()],
        );
    };

    let droits = match charger_droits_acteur(&mut tx, session.tenant_id, session.user_id).await {
        Ok(droits) => droits,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(ecart) = verifier_attribution(
        &droits,
        role.code_systeme(),
        role.permissions(),
        &portees_retenues,
    ) {
        return refuser_escalade(
            tx,
            &context,
            &session,
            &membre,
            cible_user_id,
            &role,
            &saisie.scopes,
            &ecart,
            false,
        )
        .await;
    }
    if let Err(reponse) = confirmer_octroi(&state, &context, &headers, &session, role.permissions())
    {
        let _ = tx.rollback().await;
        return reponse;
    }

    let assignment_id = Uuid::now_v7();
    let (role_kind, role_code_col, custom_role_id_col) = descripteur_role(&role);
    let insertion = sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, custom_role_id, assigned_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(assignment_id)
    .bind(session.tenant_id)
    .bind(membre.membership_id)
    .bind(role_kind)
    .bind(role_code_col.as_deref())
    .bind(custom_role_id_col)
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
                "ROLE_ALREADY_ASSIGNED",
                MESSAGE_ROLE_DEJA_ATTRIBUE,
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }
    if let Err(err) =
        enregistrer_portees_attribution(&mut tx, session.tenant_id, assignment_id, &saisie.scopes)
            .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let scope_label = if saisie.scopes.is_empty() {
        PORTEE_ETABLISSEMENT
    } else {
        PORTEE_RESTREINTE
    };
    let metadata = json!({
        "assignment_id": assignment_id,
        "user_id": cible_user_id,
        "email_masked": masquer_email(&membre.email),
        "role_kind": role_kind,
        "role_code": role.code(),
        "role_name": role.name(),
        "custom_role_id": role.custom_role_id(),
        "scope": scope_label,
        "scopes": portees_en_json(&saisie.scopes),
        "assigned_by": session.user_id,
        "self": cible_user_id == session.user_id,
    });
    let apres_attribution = json!({
        "assigned": true,
        "assignment_id": assignment_id,
        "role_kind": role_kind,
        "role_code": role.code(),
        "role_name": role.name(),
        "custom_role_id": role.custom_role_id(),
        "scope": scope_label,
        "scopes": portees_en_json(&saisie.scopes),
        "assigned_by": session.user_id,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        ACTION_ATTRIBUTION,
        membre.membership_id,
        None,
        Some(&apres_attribution),
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    if let Err(err) = droits_modifies(
        &mut tx,
        session.tenant_id,
        session.user_id,
        &[cible_user_id],
        &format!("Le rôle « {} » vous a été attribué.", role.name()),
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    let attribution = match attribution_en_json(
        &mut tx,
        session.tenant_id,
        membre.membership_id,
        assignment_id,
    )
    .await
    {
        Ok(attribution) => attribution,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (
        StatusCode::CREATED,
        Json(json!({ "assignment": attribution })),
    )
        .into_response()
}

/// Cibles d'une attribution ; aucune ligne : toute l'école.
pub async fn enregistrer_portees_attribution(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    assignment_id: Uuid,
    portees: &[PorteeCible],
) -> Result<(), sqlx::Error> {
    for portee in portees {
        sqlx::query(
            "INSERT INTO membership_role_scopes
                 (id, tenant_id, assignment_id, scope_type, scope_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(assignment_id)
        .bind(portee.scope_type.as_str())
        .bind(portee.scope_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn portees_d_attribution(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    assignment_id: Uuid,
) -> Result<Vec<PorteeCible>, sqlx::Error> {
    let lignes: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT scope_type, scope_id FROM membership_role_scopes
         WHERE tenant_id = $1 AND assignment_id = $2",
    )
    .bind(tenant_id)
    .bind(assignment_id)
    .fetch_all(conn)
    .await?;
    let mut portees = lignes
        .into_iter()
        .map(|(scope_type, scope_id)| {
            Ok(PorteeCible {
                scope_type: decoder_type_portee(&scope_type)?,
                scope_id,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    portees.sort();
    Ok(portees)
}

/// Attribution verrouillée : `(role_code, custom_role_id, version)`.
type AttributionVerrouillee = (Option<String>, Option<Uuid>, i64);

/// `PUT /api/v1/users/{user_id}/roles/{assignment_id}` — changer où vaut un rôle
/// attribué, sans le retirer. Il faut pouvoir retirer l'ancienne portée et donner la
/// nouvelle ; l'effet est immédiat, comme pour une attribution.
pub async fn changer_portee_role_membre(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Path((user_id, assignment_id)): Path<(String, String)>,
    Corps(payload): Corps<Value>,
) -> Resultat {
    let (contexte, session, tenant_id) = (&acteur.contexte, &acteur.session, acteur.tenant_id());
    let mut op = acteur.ouvrir(&etat, PERMISSION_ROLE_ASSIGN).await?;
    let membre = match parser_identifiant(&user_id) {
        Some(user_id) => charger_membre(&mut op, tenant_id, user_id)
            .await?
            .map(|membre| (user_id, membre)),
        None => None,
    };
    let Some((cible_user_id, membre)) = membre else {
        return Err(reponse_utilisateur_introuvable(contexte).into());
    };
    let Some(assignment_id) = parser_identifiant(&assignment_id) else {
        return Err(reponse_attribution_introuvable(contexte).into());
    };
    let mut details = Vec::new();
    let portees = valider_portees(&payload, &mut details);
    let version = payload.get("version").and_then(Value::as_i64);
    if version.is_none() {
        details.push("version : valeur manquante ou invalide.".to_string());
    }
    if !details.is_empty() {
        return Err(reponse_donnees_invalides(contexte, details).into());
    }
    if membre.statut != "active" {
        return Err(ErreurApi::conflit(
            "USER_STATE_INVALID",
            MESSAGE_UTILISATEUR_NON_ACTIF,
        ));
    }

    let ligne: Option<AttributionVerrouillee> = sqlx::query_as(
        "SELECT role_code, custom_role_id, version FROM membership_role_assignments
         WHERE tenant_id = $1 AND id = $2 AND membership_id = $3
         FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(assignment_id)
    .bind(membre.membership_id)
    .fetch_optional(&mut *op)
    .await?;
    let Some((role_code, custom_role_id, version_actuelle)) = ligne else {
        return Err(reponse_attribution_introuvable(contexte).into());
    };
    if version != Some(version_actuelle) {
        return Err(ErreurApi::version_perimee());
    }
    let role = match (&role_code, custom_role_id) {
        (Some(code), _) => resoudre_role_par_code(&mut op, code).await?,
        (None, Some(id)) => resoudre_role_par_id(&mut op, id).await?,
        (None, None) => None,
    };
    let Some(role) = role else {
        return Err(reponse_role_introuvable(contexte).into());
    };
    let regime = RegimeEcole::charger(&mut op, tenant_id).await?;
    if let Some(refus) = refus_du_role(&role, &regime).or_else(|| refus_de_portee(&role, &portees))
    {
        return Err(reponse_refus_role(contexte, &refus).into());
    }
    let anciennes = portees_d_attribution(&mut op, tenant_id, assignment_id).await?;
    if portees != anciennes {
        for (operation, cibles) in [("remove", &anciennes), ("assign", &portees)] {
            let effectives =
                portees_effectives(role.portees_role(), cibles).unwrap_or_else(|| cibles.to_vec());
            let droits = op.droits();
            let Err(ecart) =
                verifier_attribution(droits, role.code_systeme(), role.permissions(), &effectives)
            else {
                continue;
            };
            auditer_escalade(
                &mut op,
                contexte,
                session,
                &membre,
                cible_user_id,
                &role,
                cibles,
                &ecart,
                operation,
            )
            .await?;
            op.valider().await?;
            return Err(ErreurApi::nouvelle(
                StatusCode::FORBIDDEN,
                "PRIVILEGE_ESCALATION",
                MESSAGE_ESCALADE,
            )
            .avec_details(details_escalade(&ecart)));
        }
        confirmer_octroi(&etat, contexte, &entetes, session, role.permissions())?;
        appliquer_portee(
            &mut op,
            &membre,
            cible_user_id,
            assignment_id,
            &role,
            &anciennes,
            &portees,
        )
        .await?;
    }
    let attribution =
        attribution_en_json(&mut op, tenant_id, membre.membership_id, assignment_id).await?;
    op.valider().await?;
    Ok(Json(json!({ "assignment": attribution })).into_response())
}

async fn appliquer_portee(
    op: &mut Operation<'_>,
    membre: &MembreCible,
    cible_user_id: Uuid,
    assignment_id: Uuid,
    role: &RoleResolu,
    anciennes: &[PorteeCible],
    portees: &[PorteeCible],
) -> Result<(), ErreurApi> {
    let acteur = op.acteur;
    let tenant_id = acteur.tenant_id();
    sqlx::query("DELETE FROM membership_role_scopes WHERE tenant_id = $1 AND assignment_id = $2")
        .bind(tenant_id)
        .bind(assignment_id)
        .execute(&mut **op)
        .await?;
    enregistrer_portees_attribution(op, tenant_id, assignment_id, portees).await?;
    sqlx::query(
        "UPDATE membership_role_assignments SET version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(assignment_id)
    .execute(&mut **op)
    .await?;
    let (role_kind, _, custom_role_id) = descripteur_role(role);
    ecrire_audit(
        op,
        &crate::journal_audit::ContexteAudit::depuis_requete(
            tenant_id,
            Some(acteur.user_id()),
            &acteur.contexte,
        ),
        ACTION_PORTEE_CHANGEE,
        membre.membership_id,
        Some(&json!({ "scopes": portees_en_json(anciennes) })),
        Some(&json!({ "scopes": portees_en_json(portees) })),
        &json!({
            "assignment_id": assignment_id,
            "user_id": cible_user_id,
            "email_masked": masquer_email(&membre.email),
            "role_kind": role_kind,
            "role_code": role.code(),
            "role_name": role.name(),
            "custom_role_id": custom_role_id,
            "scopes": portees_en_json(portees),
            "previous_scopes": portees_en_json(anciennes),
            "self": cible_user_id == acteur.user_id(),
        }),
    )
    .await?;
    droits_modifies(
        op,
        tenant_id,
        acteur.user_id(),
        &[cible_user_id],
        &format!("L'endroit où vaut votre rôle « {} » a changé.", role.name()),
    )
    .await?;
    Ok(())
}

/// `DELETE /api/v1/users/{user_id}/roles/{assignment_id}` — retirer un rôle
/// attribué à un membre. Le retrait est effectif immédiatement : le jeton en
/// cours ne porte aucune permission.
pub async fn retirer_role_membre(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Path((user_id, assignment_id)): Path<(String, String)>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let Some(cible_user_id) = parser_identifiant(&user_id) else {
        return reponse_utilisateur_introuvable(&context);
    };
    let Some(assignment_id) = parser_identifiant(&assignment_id) else {
        return reponse_attribution_introuvable(&context);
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
        PERMISSION_ROLE_ASSIGN,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    let membre = match charger_membre(&mut tx, session.tenant_id, cible_user_id).await {
        Ok(Some(membre)) => membre,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_utilisateur_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let ligne: Option<LigneAttributionRetiree> = match sqlx::query_as(
        "SELECT role_kind, role_code, custom_role_id, assigned_by,
                to_char(assigned_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')
         FROM membership_role_assignments
         WHERE tenant_id = $1 AND id = $2 AND membership_id = $3
         FOR UPDATE",
    )
    .bind(session.tenant_id)
    .bind(assignment_id)
    .bind(membre.membership_id)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(ligne) => ligne,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let Some((role_kind, role_code, custom_role_id, assigned_by, assigned_at)) = ligne else {
        let _ = tx.rollback().await;
        return reponse_attribution_introuvable(&context);
    };
    let portees_lignes: Vec<(String, Option<Uuid>)> = match sqlx::query_as(
        "SELECT scope_type, scope_id
         FROM membership_role_scopes
         WHERE tenant_id = $1 AND assignment_id = $2
         ORDER BY scope_type, scope_id NULLS FIRST",
    )
    .bind(session.tenant_id)
    .bind(assignment_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let mut portees = Vec::with_capacity(portees_lignes.len());
    for (scope_type, scope_id) in portees_lignes {
        let scope_type = match decoder_type_portee(&scope_type) {
            Ok(scope_type) => scope_type,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        };
        portees.push(PorteeCible {
            scope_type,
            scope_id,
        });
    }
    portees.sort();

    let role_resolu = match (&role_code, custom_role_id) {
        (Some(code), _) => match resoudre_role_par_code(&mut tx, code).await {
            Ok(role) => role,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        },
        (None, Some(id)) => match resoudre_role_par_id(&mut tx, id).await {
            Ok(role) => role,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        },
        (None, None) => None,
    };
    if let Some(role) = &role_resolu {
        let effectives =
            portees_effectives(role.portees_role(), &portees).unwrap_or_else(|| portees.clone());
        let droits = match charger_droits_acteur(&mut tx, session.tenant_id, session.user_id).await
        {
            Ok(droits) => droits,
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        };
        if let Err(ecart) = verifier_attribution(
            &droits,
            role.code_systeme(),
            role.permissions(),
            &effectives,
        ) {
            return refuser_escalade(
                tx,
                &context,
                &session,
                &membre,
                cible_user_id,
                role,
                &portees,
                &ecart,
                true,
            )
            .await;
        }
    }
    let role_nom = role_resolu
        .as_ref()
        .map(|role| role.name().to_string())
        .or_else(|| role_code.clone())
        .unwrap_or_default();
    let role_permissions = role_resolu
        .as_ref()
        .map(|role| role.permissions().to_vec())
        .unwrap_or_default();
    let role_code_affiche = role_resolu
        .as_ref()
        .map(|role| role.code().to_string())
        .or(role_code)
        .unwrap_or_default();

    let suppression = sqlx::query(
        "DELETE FROM membership_role_assignments
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(session.tenant_id)
    .bind(assignment_id)
    .execute(&mut *tx)
    .await;
    match suppression {
        Ok(resultat) if resultat.rows_affected() == 1 => {}
        Ok(_) => {
            let _ = tx.rollback().await;
            return reponse_attribution_introuvable(&context);
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let scope_label = if portees.is_empty() {
        PORTEE_ETABLISSEMENT
    } else {
        PORTEE_RESTREINTE
    };
    let metadata = json!({
        "assignment_id": assignment_id,
        "user_id": cible_user_id,
        "email_masked": masquer_email(&membre.email),
        "role_kind": role_kind,
        "role_code": role_code_affiche,
        "role_name": role_nom,
        "custom_role_id": custom_role_id,
        "permissions": role_permissions,
        "scope": scope_label,
        "scopes": portees_en_json(&portees),
        "assigned_by": assigned_by,
        "assigned_at": assigned_at,
        "removed_by": session.user_id,
        "self": cible_user_id == session.user_id,
    });
    let avant_retrait = json!({
        "assigned": true,
        "assignment_id": assignment_id,
        "role_kind": role_kind,
        "role_code": role_code_affiche,
        "role_name": role_nom,
        "custom_role_id": custom_role_id,
        "scope": scope_label,
        "scopes": portees_en_json(&portees),
        "assigned_by": assigned_by,
        "assigned_at": assigned_at,
    });
    let apres_retrait = json!({ "assigned": false });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        ACTION_RETRAIT,
        membre.membership_id,
        Some(&avant_retrait),
        Some(&apres_retrait),
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    if let Err(err) = droits_modifies(
        &mut tx,
        session.tenant_id,
        session.user_id,
        &[cible_user_id],
        &format!("Le rôle « {role_nom} » vous a été retiré."),
    )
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
