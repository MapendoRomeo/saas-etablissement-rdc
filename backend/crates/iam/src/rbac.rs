//! Catalogue de permissions et rôles système (US-03-01, FR-IAM-004,
//! FR-IAM-012, PRD § 9).
//!
//! Le module est pur (aucune I/O) : il fournit la liste de référence des
//! permissions du PRD § 9.1 (106 codes uniques, format `domaine.action`), les
//! prédicats de format et de séparation SaaS / tenant, et les listes de
//! référence des rôles système (12 rôles de tenant) et des rôles globaux SaaS
//! (2 rôles). La source de vérité en base est la migration
//! `0012_iam_permissions_roles.sql` ; les tests d'intégration vérifient
//! l'égalité exacte entre le seed et ces constantes.

/// Les 106 permissions uniques du PRD § 9.1 (triées par code).
///
/// Le PRD liste `contract.read` dans deux domaines ; il n'est compté qu'une
/// fois. `academic.class_subject.manage` apparaît dans des cas d'usage mais
/// pas dans le catalogue du PRD : il n'est pas seedé.
pub const PERMISSIONS_PRD: &[&str] = &[
    // Permissions de tenant (91)
    "academic.class.manage",
    "academic.class.read",
    "academic.structure.manage",
    "academic.subject.manage",
    "academic.timetable_slot.manage",
    "academic.year.manage",
    "assignment.manage",
    "attendance.create",
    "attendance.justify",
    "attendance.read",
    "attendance.update",
    "audit.read",
    "contract.create",
    "contract.read",
    "contract.update",
    "document.delete",
    "document.read",
    "document.upload",
    "employee.archive",
    "employee.create",
    "employee.read",
    "employee.update",
    "enrollment.create",
    "enrollment.read",
    "enrollment.transfer",
    "enrollment.update",
    "exam.create",
    "exam.publish",
    "exam.read",
    "exam.update",
    "exchange_rate.manage",
    "expense.manage",
    "expense.read",
    "fee.manage",
    "fee.read",
    "grade.create",
    "grade.publish",
    "grade.read",
    "grade.update",
    "invoice.create",
    "invoice.read",
    "invoice.update",
    "invoice.void",
    "library.manage",
    "library.read",
    "loan.create",
    "loan.return",
    "notification.send",
    "notification.template.manage",
    "parent.link.manage",
    "parent.read",
    "payment.create",
    "payment.read",
    "payment.refund",
    "payment.update",
    "payroll.approve",
    "payroll.create",
    "payroll.pay",
    "payroll.read",
    "report.export",
    "report.read",
    "reportcard.generate",
    "reportcard.publish",
    "reportcard.read",
    "reportcard.template.manage",
    "role.assign",
    "role.create",
    "role.delete",
    "role.read",
    "role.update",
    "salary.manage",
    "salary.read",
    "student.archive",
    "student.create",
    "student.medical.read",
    "student.read",
    "student.restore",
    "student.update",
    "teacher.manage",
    "teacher.read",
    "tenant.settings.read",
    "tenant.settings.update",
    "tenant.subscription.read",
    "timetable.manage",
    "timetable.publish",
    "timetable.read",
    "user.create",
    "user.disable",
    "user.read",
    "user.session.revoke",
    "user.update",
    // Permissions globales de la plateforme SaaS (15)
    "saas.admin.manage",
    "saas.billing.manage",
    "saas.billing.read",
    "saas.expense.manage",
    "saas.plan.manage",
    "saas.report.export",
    "saas.settings.manage",
    "saas.stats.read",
    "saas.subscription.manage",
    "saas.subscription.read",
    "saas.support.access",
    "saas.tenant.approve",
    "saas.tenant.archive",
    "saas.tenant.read",
    "saas.tenant.suspend",
];

/// Préfixe réservé au domaine global de la plateforme.
pub const PREFIXE_DOMAINE_SAAS: &str = "saas.";

/// Rôles globaux SaaS (PRD § 9.2), totalement séparés des rôles de tenant.
pub const ROLES_SAAS: &[&str] = &["SUPER_ADMIN", "SUPER_COMPTABLE"];

/// Rôles système de tenant fournis prêts à l'emploi (PRD § 9.2), triés.
pub const ROLES_SYSTEME: &[&str] = &[
    "BIBLIOTHECAIRE",
    "COMPTABLE",
    "DIRECTEUR",
    "DIRECTEUR_DISCIPLINES",
    "DIRECTEUR_ETUDES",
    "ELEVE",
    "ENSEIGNANT",
    "PARENT",
    "PERSONNEL",
    "PREFET_ETUDES",
    "PROMOTEUR",
    "SURVEILLANT",
];

/// Rôle fourni pour une partie de l'école (PRD § 9.2, « classes affectées ») : le donner
/// demande de dire où il vaut. « Toute l'école » est alors la cible `school`, jamais un
/// oubli.
pub fn role_demande_portee(code: &str) -> bool {
    code == "SURVEILLANT"
}

/// Niveaux d'enseignement auxquels un rôle fourni se limite d'ordinaire (PRD § 9.2,
/// « Rôle limité aux niveaux fondamentaux ») : proposés à qui l'attribue, jamais imposés.
pub fn niveaux_proposes(code: &str) -> &'static [&'static str] {
    match code {
        "DIRECTEUR" => &["maternelle", "primaire"],
        _ => &[],
    }
}

/// Domaines où tout ce qui n'est pas une lecture engage l'argent, les comptes ou
/// les droits d'autrui.
const DOMAINES_SENSIBLES: &[&str] = &[
    "contract",
    "exchange_rate",
    "expense",
    "fee",
    "invoice",
    "payment",
    "payroll",
    "role",
    "salary",
    "tenant",
    "user",
];

/// Lectures confidentielles à elles seules.
const LECTURES_SENSIBLES: &[&str] = &["audit.read", "salary.read", "student.medical.read"];

/// Donner ces permissions exige une identité confirmée à l'instant (architecture
/// § 7.4) : une session laissée ouverte ne doit pas suffire à faire d'un compte
/// un comptable ou un directeur.
pub fn octroi_sensible(permissions: &[String]) -> bool {
    permissions.iter().any(|code| {
        let domaine = code.split('.').next().unwrap_or_default();
        LECTURES_SENSIBLES.contains(&code.as_str())
            || (DOMAINES_SENSIBLES.contains(&domaine) && !code.ends_with(".read"))
    })
}

/// Valide le format d'une permission (`domaine.action`, segments en
/// minuscules, `[a-z][a-z0-9_]*`, 100 caractères au plus).
///
/// Le format applique la même expression que la contrainte SQL
/// `permissions_code_check` : au moins deux segments séparés par un point.
pub fn est_permission_valide(code: &str) -> bool {
    if code.is_empty() || code.len() > 100 {
        return false;
    }
    let mut segments = code.split('.');
    let premier = segments.next().unwrap_or_default();
    let mut nombre = 1;
    if !segment_valide(premier) {
        return false;
    }
    for segment in segments {
        nombre += 1;
        if !segment_valide(segment) {
            return false;
        }
    }
    nombre >= 2
}

fn segment_valide(segment: &str) -> bool {
    let mut caracteres = segment.chars();
    let Some(premier) = caracteres.next() else {
        return false;
    };
    premier.is_ascii_lowercase()
        && caracteres.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Une permission appartient au domaine global SaaS (`saas.*`).
pub fn est_permission_saas(code: &str) -> bool {
    code.starts_with(PREFIXE_DOMAINE_SAAS)
}

/// Le code de rôle est réservé à la plateforme SaaS (`SUPER_ADMIN`,
/// `SUPER_COMPTABLE`) et ne peut jamais être attribué à un rôle de tenant.
pub fn est_role_saas_reserve(code: &str) -> bool {
    ROLES_SAAS.contains(&code)
}

/// Le code correspond à l'un des rôles système de tenant fournis.
pub fn est_role_systeme(code: &str) -> bool {
    ROLES_SYSTEME.contains(&code)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn le_catalogue_du_prd_est_complet_unique_et_bien_forme() {
        assert_eq!(PERMISSIONS_PRD.len(), 106, "106 codes uniques attendus");
        let uniques: BTreeSet<&str> = PERMISSIONS_PRD.iter().copied().collect();
        assert_eq!(uniques.len(), PERMISSIONS_PRD.len(), "doublon détecté");
        for code in PERMISSIONS_PRD {
            assert!(
                est_permission_valide(code),
                "code invalide au catalogue : {code}"
            );
        }
        let saas = PERMISSIONS_PRD
            .iter()
            .filter(|code| est_permission_saas(code))
            .count();
        assert_eq!(saas, 15, "15 permissions SaaS attendues");
        assert_eq!(
            PERMISSIONS_PRD.len() - saas,
            91,
            "91 permissions de tenant attendues"
        );
        for code in PERMISSIONS_PRD {
            let domaine = code.split('.').next().unwrap_or_default();
            assert_eq!(
                est_permission_saas(code),
                domaine == "saas",
                "domaine SaaS incohérent : {code}"
            );
        }
    }

    #[test]
    fn le_format_des_permissions_est_strict() {
        for valide in [
            "student.read",
            "academic.timetable_slot.manage",
            "saas.tenant.read",
            "exchange_rate.manage",
        ] {
            assert!(est_permission_valide(valide), "refusé à tort : {valide}");
        }
        for invalide in [
            "",
            "student",
            "Student.read",
            "student.",
            ".read",
            "student..read",
            "student.R EAD",
            "student.read-more",
            "1student.read",
            &format!("a.{}", "b".repeat(99)),
        ] {
            assert!(
                !est_permission_valide(invalide),
                "accepté à tort : {invalide:?}"
            );
        }
    }

    #[test]
    fn seules_les_permissions_d_argent_de_comptes_et_de_droits_rendent_un_octroi_sensible() {
        let sensibles: Vec<&str> = PERMISSIONS_PRD
            .iter()
            .copied()
            .filter(|code| octroi_sensible(&[(*code).to_string()]))
            .collect();
        assert_eq!(
            sensibles,
            [
                "audit.read",
                "contract.create",
                "contract.update",
                "exchange_rate.manage",
                "expense.manage",
                "fee.manage",
                "invoice.create",
                "invoice.update",
                "invoice.void",
                "payment.create",
                "payment.refund",
                "payment.update",
                "payroll.approve",
                "payroll.create",
                "payroll.pay",
                "role.assign",
                "role.create",
                "role.delete",
                "role.update",
                "salary.manage",
                "salary.read",
                "student.medical.read",
                "tenant.settings.update",
                "user.create",
                "user.disable",
                "user.session.revoke",
                "user.update",
            ]
        );

        // Une seule suffit, au milieu de lectures ordinaires.
        let demandees = |codes: &[&str]| codes.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        assert!(!octroi_sensible(&[]));
        assert!(!octroi_sensible(&demandees(&[
            "payment.read",
            "grade.update"
        ])));
        assert!(octroi_sensible(&demandees(&[
            "payment.read",
            "payment.refund"
        ])));
    }

    #[test]
    fn les_roles_saas_et_systeme_sont_totalement_separes() {
        assert_eq!(ROLES_SAAS.len(), 2);
        assert_eq!(ROLES_SYSTEME.len(), 12);
        let uniques: BTreeSet<&str> = ROLES_SYSTEME.iter().copied().collect();
        assert_eq!(uniques.len(), ROLES_SYSTEME.len(), "doublon de rôle");
        for role in ROLES_SYSTEME {
            assert!(
                crate::validate_role_code(role),
                "format de rôle invalide : {role}"
            );
            assert!(
                !est_role_saas_reserve(role),
                "un rôle système ne peut pas être un rôle SaaS : {role}"
            );
            assert!(est_role_systeme(role));
        }
        for role in ROLES_SAAS {
            assert!(est_role_saas_reserve(role));
            assert!(!est_role_systeme(role));
        }
        assert!(est_role_saas_reserve("SUPER_ADMIN"));
        assert!(est_role_saas_reserve("SUPER_COMPTABLE"));
        assert!(!est_role_saas_reserve("DIRECTEUR"));
    }
}
