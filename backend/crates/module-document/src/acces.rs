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
//! d'un rôle PARENT n'ouvre rien d'autre que ses enfants.

use std::collections::BTreeSet;

use socle::{ErreurApi, Operation};
use uuid::Uuid;

pub const LECTURE: &str = "document.read";
pub const DEPOT: &str = "document.upload";
pub const SUPPRESSION: &str = "document.delete";

const ROLES_FAMILLE: [&str; 2] = ["PARENT", "ELEVE"];

/// Droits documentaires d'un acteur, liés aux paramètres `$2` à `$5` de
/// [`condition_acces`].
#[derive(Debug, Clone, Default)]
pub struct Droits {
    /// Enfants vérifiés, ou soi-même.
    pub eleves: Vec<Uuid>,
    pub classes: Vec<Uuid>,
    /// Aucune limite de classe.
    pub complet: bool,
    /// Permissions tenues d'un rôle d'équipe.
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
        let permissions = if proprietaire {
            op.droits().permissions.iter().cloned().collect()
        } else {
            let attributions =
                socle::attributions_roles::charger_attributions_effectives(op, tenant_id, membre)
                    .await?;
            let equipe: BTreeSet<String> = attributions
                .into_iter()
                .filter(|a| {
                    !a.role_systeme
                        .as_deref()
                        .is_some_and(|role| ROLES_FAMILLE.contains(&role))
                })
                .flat_map(|a| a.permissions)
                .collect();
            equipe.into_iter().collect()
        };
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
        "(('document.read' = ANY($5)
           AND CASE d.owner_type
               WHEN 'school' THEN true
               WHEN 'student' THEN 'student.read' = ANY($5) AND ($4 OR EXISTS (
                   SELECT 1 FROM enrollments e
                    WHERE e.tenant_id = d.tenant_id AND e.student_id = d.owner_id
                      AND e.status = 'active' AND e.class_id = ANY($3)))
               WHEN 'class' THEN 'academic.class.read' = ANY($5)
                   AND ($4 OR d.owner_id = ANY($3))
               WHEN 'justification' THEN 'attendance.read' = ANY($5) AND ($4 OR EXISTS (
                   SELECT 1 FROM absence_justifications j
                     JOIN enrollments e ON e.tenant_id = j.tenant_id AND e.id = j.enrollment_id
                    WHERE j.tenant_id = d.tenant_id AND j.id = d.owner_id
                      AND e.class_id = ANY($3)))
               WHEN 'employee' THEN 'contract.read' = ANY($5) AND $4
               WHEN 'contract' THEN 'contract.read' = ANY($5) AND $4
               WHEN 'expense' THEN 'expense.read' = ANY($5) AND $4
               ELSE false END
           AND (d.access_level <> 'restricted' OR CASE
               WHEN d.category = 'medical' THEN 'student.medical.read'
               WHEN d.owner_type = 'school' THEN 'tenant.settings.update'
               WHEN d.owner_type = 'student' THEN 'student.update'
               WHEN d.owner_type = 'class' THEN 'academic.class.manage'
               WHEN d.owner_type = 'justification' THEN 'attendance.justify'
               WHEN d.owner_type = 'employee' THEN 'employee.update'
               WHEN d.owner_type = 'contract' THEN 'salary.read'
               ELSE 'expense.manage' END = ANY($5)))
          OR (d.access_level = 'family' AND d.status = 'available'
              AND d.owner_type = 'student' AND d.owner_id = ANY($2)))"
    };
}
