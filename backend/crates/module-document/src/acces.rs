//! Qui voit quel document (US-15-03, FR-DOC-003, FR-DOC-004).
//!
//! - **équipe** : `document.read`, la permission de lecture de l'entité liée
//!   (`student.read`, `employee.read`…) et son périmètre de classes ;
//! - **restreint** : en plus, la permission sensible du domaine
//!   (`student.medical.read` pour un document médical, `salary.read` pour un
//!   contrat, la permission de modification sinon) ;
//! - **famille** : un parent ou un élève ne voit que les documents disponibles
//!   de ses enfants, ou de lui-même, marqués `family`.
//!
//! Les droits d'équipe ne viennent que des rôles d'équipe : le `student.read`
//! d'un rôle PARENT n'ouvre rien d'autre que ses enfants. Et chaque permission ne
//! vaut que pour les classes du rôle qui l'accorde : diriger une classe n'ouvre
//! pas les pièces médicales d'une autre, où l'on ne fait qu'enseigner.

use std::collections::BTreeMap;

use socle::{ErreurApi, Operation};
use uuid::Uuid;

pub const LECTURE: &str = "document.read";
pub const DEPOT: &str = "document.upload";
pub const SUPPRESSION: &str = "document.delete";

const ROLES_FAMILLE: [&str; 2] = ["PARENT", "ELEVE"];

/// Permissions lues par [`condition_acces`].
const EMPLOYEES: [&str; 14] = [
    LECTURE,
    "student.read",
    "student.update",
    "student.medical.read",
    "academic.class.read",
    "academic.class.manage",
    "attendance.read",
    "attendance.justify",
    "contract.read",
    "salary.read",
    "employee.update",
    "expense.read",
    "expense.manage",
    "tenant.settings.update",
];

/// Droits documentaires d'un acteur, liés aux paramètres `$2` à `$5` de
/// [`condition_acces`].
#[derive(Debug, Clone, Default)]
pub struct Droits {
    /// Enfants vérifiés, ou soi-même.
    pub eleves: Vec<Uuid>,
    pub classes: Vec<Uuid>,
    /// Aucune limite de classe.
    pub complet: bool,
    /// Permissions tenues d'un rôle d'équipe : le code, puis `code:*` si elle
    /// vaut pour tout l'établissement ou `code:<classe>` pour chaque classe.
    pub permissions: Vec<String>,
}

impl Droits {
    /// Droits accordés par `permission` (lecture, dépôt ou suppression).
    pub async fn charger(op: &mut Operation<'_>, permission: &str) -> Result<Self, ErreurApi> {
        let (tenant_id, membre) = (op.acteur.tenant_id(), op.acteur.session.membership_id);
        let perimetre = op.perimetre(permission).await?;
        let proprietaire: bool = sqlx::query_scalar(
            "SELECT is_owner FROM tenant_memberships WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(membre)
        .fetch_one(&mut **op)
        .await?;
        // Le périmètre d'une permission ne dépend que des rôles qui l'accordent :
        // il se calcule une fois par combinaison de rôles.
        let mut groupes: BTreeMap<Vec<usize>, Vec<&str>> = BTreeMap::new();
        if proprietaire {
            groupes.insert(Vec::new(), EMPLOYEES.to_vec());
        } else {
            let mut equipe =
                socle::attributions_roles::charger_attributions_effectives(op, tenant_id, membre)
                    .await?;
            equipe.retain(|a| {
                !a.role_systeme
                    .as_deref()
                    .is_some_and(|role| ROLES_FAMILLE.contains(&role))
            });
            for code in EMPLOYEES {
                let roles: Vec<usize> = equipe
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.permissions.iter().any(|permission| permission == code))
                    .map(|(rang, _)| rang)
                    .collect();
                if !roles.is_empty() {
                    groupes.entry(roles).or_default().push(code);
                }
            }
        }
        let mut permissions = Vec::new();
        for codes in groupes.into_values() {
            let portee = op.perimetre(codes[0]).await?;
            let classes = portee.classes_visibles();
            for code in codes {
                permissions.push(code.to_string());
                if portee.complet {
                    permissions.push(format!("{code}:*"));
                } else {
                    permissions.extend(classes.iter().map(|classe| format!("{code}:{classe}")));
                }
            }
        }
        Ok(Self {
            eleves: perimetre.eleves.clone(),
            classes: perimetre.classes_visibles(),
            complet: perimetre.complet,
            permissions,
        })
    }

    pub fn detient(&self, permission: &str) -> bool {
        self.permissions.iter().any(|code| code == permission)
    }

    /// Rôle d'équipe donnant accès aux documents.
    pub fn equipe(&self) -> bool {
        self.detient(LECTURE)
    }
}

/// Permission qui ouvre en plus un document restreint.
#[macro_export]
#[doc(hidden)]
macro_rules! permission_sensible {
    () => {
        "CASE WHEN d.category = 'medical' THEN 'student.medical.read'
              WHEN d.owner_type = 'school' THEN 'tenant.settings.update'
              WHEN d.owner_type = 'student' THEN 'student.update'
              WHEN d.owner_type = 'class' THEN 'academic.class.manage'
              WHEN d.owner_type = 'justification' THEN 'attendance.justify'
              WHEN d.owner_type = 'employee' THEN 'employee.update'
              WHEN d.owner_type = 'contract' THEN 'salary.read'
              ELSE 'expense.manage' END"
    };
}

/// Lecture de l'entité (`$lecture`), et permission sensible d'un document
/// restreint : partout, ou pour la classe `$classe`.
#[macro_export]
#[doc(hidden)]
macro_rules! accordee {
    ($lecture:literal) => {
        concat!(
            "('",
            $lecture,
            ":*' = ANY($5) AND (d.access_level <> 'restricted' OR ",
            $crate::permission_sensible!(),
            " || ':*' = ANY($5)))"
        )
    };
    ($lecture:literal, $classe:literal) => {
        concat!(
            "(('",
            $lecture,
            ":*' = ANY($5) OR '",
            $lecture,
            ":' || ",
            $classe,
            " = ANY($5)) AND (d.access_level <> 'restricted' OR ",
            $crate::permission_sensible!(),
            " || ':*' = ANY($5) OR ",
            $crate::permission_sensible!(),
            " || ':' || ",
            $classe,
            " = ANY($5)))"
        )
    };
}

/// Condition SQL d'accès à `documents d` : `$1` établissement, `$2` élèves de
/// la famille, `$3` classes, `$4` accès complet, `$5` permissions d'équipe.
///
/// Voir l'annuaire du personnel (`employee.read`, donné au bibliothécaire) ne
/// suffit pas à lire un diplôme ou une pièce d'identité : il faut l'accès aux
/// dossiers administratifs (`contract.read`).
///
/// Macro plutôt que constante : sqlx n'accepte que des requêtes littérales, et
/// la même règle doit servir à la liste comme à la lecture d'un document.
#[macro_export]
#[doc(hidden)]
macro_rules! condition_acces {
    () => {
        concat!(
            "(('document.read' = ANY($5)
           AND CASE d.owner_type
               WHEN 'school' THEN d.access_level <> 'restricted' OR ",
            $crate::permission_sensible!(),
            " || ':*' = ANY($5)
               WHEN 'student' THEN ($4 AND ",
            $crate::accordee!("student.read"),
            ") OR EXISTS (
                   SELECT 1 FROM enrollments e
                    WHERE e.tenant_id = d.tenant_id AND e.student_id = d.owner_id
                      AND e.status = 'active' AND ($4 OR e.class_id = ANY($3))
                      AND ",
            $crate::accordee!("student.read", "e.class_id"),
            ")
               WHEN 'class' THEN ($4 OR d.owner_id = ANY($3)) AND ",
            $crate::accordee!("academic.class.read", "d.owner_id"),
            "
               WHEN 'justification' THEN EXISTS (
                   SELECT 1 FROM absence_justifications j
                     JOIN enrollments e ON e.tenant_id = j.tenant_id AND e.id = j.enrollment_id
                    WHERE j.tenant_id = d.tenant_id AND j.id = d.owner_id
                      AND ($4 OR e.class_id = ANY($3))
                      AND ",
            $crate::accordee!("attendance.read", "e.class_id"),
            ")
               WHEN 'employee' THEN $4 AND ",
            $crate::accordee!("contract.read"),
            "
               WHEN 'contract' THEN $4 AND ",
            $crate::accordee!("contract.read"),
            "
               WHEN 'expense' THEN $4 AND ",
            $crate::accordee!("expense.read"),
            "
               ELSE false END)
          OR (d.access_level = 'family' AND d.status = 'available'
              AND d.owner_type = 'student' AND d.owner_id = ANY($2)))"
        )
    };
}
