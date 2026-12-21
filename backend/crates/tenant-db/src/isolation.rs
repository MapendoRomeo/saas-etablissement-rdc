//! Inventaire de la matrice d'isolation croisée (US-04-03, architecture
//! § 6.6 et PRD § 10).
//!
//! Toute table métier de `public` doit être déclarée dans [`MODULES_EXPOSES`]
//! (contrôlé en CI par `verifier_modules_isoles` dans
//! `backend/crates/worker/tests/migrations_integration.rs`) et le rapport
//! [`docs/security/isolation-coverage.md`] doit référencer chaque module et
//! chaque vecteur (test unitaire ci-dessous). Ajouter un module sans ses tests
//! d'accès par identifiant d'un autre tenant ou sans mettre à jour le rapport
//! fait donc échouer la CI.

/// Module exposé recensé dans la matrice d'isolation croisée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleExpose {
    /// Code stable du module dans le rapport de couverture.
    pub code: &'static str,
    /// Table métier PostgreSQL qui porte les données du module.
    pub table: &'static str,
    /// Fichiers de tests d'isolation qui couvrent le module.
    pub tests: &'static str,
}

/// Modules exposés à ce jour. Toute nouvelle table métier doit y être ajoutée.
pub const MODULES_EXPOSES: &[ModuleExpose] = &[
    ModuleExpose {
        code: "iam.appartenances",
        table: "tenant_memberships",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/isolation_tests.rs",
    },
    ModuleExpose {
        code: "iam.invitations",
        table: "tenant_invitations",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/iam_tests.rs",
    },
    ModuleExpose {
        code: "audit.journal",
        table: "audit_events",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/iam_tests.rs",
    },
    ModuleExpose {
        code: "iam.roles_personnalises",
        table: "custom_roles",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/roles_personnalises_tests.rs",
    },
    ModuleExpose {
        code: "iam.permissions_roles_personnalises",
        table: "custom_role_permissions",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/roles_personnalises_tests.rs",
    },
    ModuleExpose {
        code: "iam.portees_roles_personnalises",
        table: "custom_role_scopes",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/roles_personnalises_tests.rs",
    },
    ModuleExpose {
        code: "iam.niveaux_education",
        table: "tenant_education_levels",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/attributions_roles_tests.rs",
    },
    ModuleExpose {
        code: "iam.attributions_roles",
        table: "membership_role_assignments",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/attributions_roles_tests.rs",
    },
    ModuleExpose {
        code: "iam.portees_attributions_roles",
        table: "membership_role_scopes",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/api/src/attributions_roles_tests.rs",
    },
];

/// Vecteurs d'attaque couverts par la suite d'isolation (architecture § 6.6) :
/// `(code, libellé)`.
pub const VECTEURS_ISOLATION: &[(&str, &str)] = &[
    ("identifiant", "Accès par identifiant d'un autre tenant"),
    ("path", "Accès par changement de paramètre ou de chemin"),
    ("payload", "Ajout d'un tenant_id forgé dans un payload"),
    ("cache", "Lecture via le mauvais cache Redis"),
    ("stockage", "Accès à une URL S3 signée d'un autre tenant"),
    ("job", "Exécution d'un job avec un tenant forgé"),
    ("contexte_db", "Oubli du contexte SET LOCAL"),
    ("role_db", "Rôle DB applicatif sans politique RLS"),
];

#[cfg(test)]
mod tests {
    use super::*;

    const RAPPORT_MD: &str = include_str!("../../../../docs/security/isolation-coverage.md");

    #[test]
    fn le_rapport_de_couverture_reference_chaque_module_et_vecteur() {
        for module in MODULES_EXPOSES {
            assert!(
                !module.code.is_empty() && RAPPORT_MD.contains(module.code),
                "module exposé absent du rapport de couverture : {}",
                module.code
            );
        }
        for (code, _libelle) in VECTEURS_ISOLATION {
            assert!(
                RAPPORT_MD.contains(code),
                "vecteur d'isolation absent du rapport de couverture : {code}"
            );
        }
    }
}
