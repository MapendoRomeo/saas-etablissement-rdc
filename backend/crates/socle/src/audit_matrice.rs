//! Matrice des actions sensibles et de leurs événements d'audit (US-18-02,
//! FR-AUD-003, architecture § 13.3 et § 13.4).
//!
//! Ce module est la source de vérité de la couverture d'audit :
//! - [`CATEGORIES_SENSIBLES`] recense les catégories d'actions sensibles
//!   exigées par FR-AUD-003 et l'état de leur couverture ;
//! - [`ACTIONS_AUDIT`] recense chaque code d'événement écrit par
//!   l'application, sa catégorie, sa description et le test qui le vérifie ;
//! - [`ecrire_evenement`](crate::journal_audit::ecrire_evenement) refuse
//!   d'écrire une action non répertoriée ici.
//!
//! Les tests unitaires de ce module forment la garde-fou CI :
//! 1. toute action (`iam.*`, `tenant.*`, `audit.*`) écrite dans le code
//!    source doit être déclarée dans [`ACTIONS_AUDIT`] ;
//! 2. chaque action déclarée doit être référencée dans
//!    `docs/security/matrice-audit-actions-sensibles.md` ;
//! 3. chaque action déclarée doit être couverte par un test existant
//!    (fichier et fonction cités) ;
//! 4. une catégorie encore marquée « prévue » ne peut porter aucune action
//!    tant que son statut n'est pas mis à jour.
//!
//! Ajouter une action sensible sans la déclarer ici, sans test ou sans mettre
//! à jour le rapport de couverture fait donc échouer la CI.

// Les métadonnées (catégories, libellés, tests) sont consommées par la
// garde-fou CI et le rapport de couverture ; seule la liste des codes est
// lue à l'exécution par `verifier_action`.
#![allow(dead_code)]

/// Catégorie d'action sensible (FR-AUD-003 et architecture § 13.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategorieAudit {
    Authentification,
    Invitations,
    RolesPermissions,
    SuppressionArchivage,
    ConfigurationSensible,
    JournalAudit,
    Notes,
    Paiements,
    Remboursements,
    Salaires,
    Publications,
    Scolarite,
    Presences,
    Personnel,
    DonneesSensibles,
    Finances,
    Documents,
    Plateforme,
}

/// Statut de couverture d'une catégorie sensible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatutCouverture {
    /// Les actions sensibles disponibles de la catégorie sont instrumentées
    /// et couvertes par un test.
    Instrumentee,
    /// La fonctionnalité porteuse n'est pas encore livrée ; la garde-fou CI
    /// impose l'audit dès son ajout.
    Prevue,
}

/// Catégorie sensible suivie dans le rapport de couverture.
#[derive(Debug, Clone, Copy)]
pub struct CategorieSensible {
    pub categorie: CategorieAudit,
    pub code: &'static str,
    pub libelle: &'static str,
    pub reference: &'static str,
    pub statut: StatutCouverture,
    pub vague: &'static str,
    pub stories: &'static str,
}

/// Catégories sensibles de la matrice (FR-AUD-003 + architecture § 13.4).
pub const CATEGORIES_SENSIBLES: &[CategorieSensible] = &[
    CategorieSensible {
        categorie: CategorieAudit::Authentification,
        code: "authentification",
        libelle: "Authentification, sessions et MFA",
        reference: "FR-AUTH, architecture § 13.4",
        statut: StatutCouverture::Instrumentee,
        vague: "V0",
        stories: "US-02-01 à US-02-08",
    },
    CategorieSensible {
        categorie: CategorieAudit::Invitations,
        code: "invitations",
        libelle: "Invitations et activation de compte",
        reference: "FR-IAM, architecture § 13.4",
        statut: StatutCouverture::Instrumentee,
        vague: "V0",
        stories: "US-02-01, US-03-05",
    },
    CategorieSensible {
        categorie: CategorieAudit::RolesPermissions,
        code: "roles_permissions",
        libelle: "Rôles, permissions et attributions",
        reference: "FR-AUD-003 (rôles, permissions)",
        statut: StatutCouverture::Instrumentee,
        vague: "V0",
        stories: "US-03-02, US-03-03, US-03-04, US-03-06",
    },
    CategorieSensible {
        categorie: CategorieAudit::SuppressionArchivage,
        code: "suppression_archivage",
        libelle: "Suppression et archivage",
        reference: "FR-AUD-003 (suppression/archivage)",
        statut: StatutCouverture::Instrumentee,
        vague: "V0",
        stories: "US-03-02, US-03-05, US-05-02",
    },
    CategorieSensible {
        categorie: CategorieAudit::ConfigurationSensible,
        code: "configuration_sensible",
        libelle: "Configuration sensible",
        reference: "FR-AUD-003 (configuration sensible)",
        statut: StatutCouverture::Instrumentee,
        vague: "V0",
        stories: "US-03-06, US-05-01, US-05-02 ; à compléter par US-06-01, US-11-01, US-12-01, US-13-01, US-13-10, US-14-01",
    },
    CategorieSensible {
        categorie: CategorieAudit::JournalAudit,
        code: "journal_audit",
        libelle: "Journal d'audit et export",
        reference: "FR-AUD-004, architecture § 13.4 (export massif)",
        statut: StatutCouverture::Instrumentee,
        vague: "V0",
        stories: "US-03-07",
    },
    CategorieSensible {
        categorie: CategorieAudit::Notes,
        code: "notes",
        libelle: "Notes et résultats",
        reference: "FR-AUD-003 (note)",
        statut: StatutCouverture::Instrumentee,
        vague: "V3A",
        stories: "US-11-03.c, US-11-04, US-12-07",
    },
    CategorieSensible {
        categorie: CategorieAudit::Paiements,
        code: "paiements",
        libelle: "Paiements et encaissements",
        reference: "FR-AUD-003 (paiement)",
        statut: StatutCouverture::Instrumentee,
        vague: "V3B",
        stories: "US-13-04, US-13-05, US-05-05",
    },
    CategorieSensible {
        categorie: CategorieAudit::Remboursements,
        code: "remboursements",
        libelle: "Remboursements et annulations",
        reference: "FR-AUD-003 (remboursement)",
        statut: StatutCouverture::Instrumentee,
        vague: "V3B",
        stories: "US-13-08",
    },
    CategorieSensible {
        categorie: CategorieAudit::Salaires,
        code: "salaires",
        libelle: "Salaires et paie",
        reference: "FR-AUD-003 (salaire)",
        statut: StatutCouverture::Instrumentee,
        vague: "V3B",
        stories: "US-14-03, US-14-04, US-14-05.c",
    },
    CategorieSensible {
        categorie: CategorieAudit::Publications,
        code: "publications",
        libelle: "Publications (bulletins, emploi du temps…)",
        reference: "FR-AUD-003 (publication)",
        statut: StatutCouverture::Instrumentee,
        vague: "V2/V3A",
        stories: "US-09-03, US-12-05, US-12-07",
    },
    CategorieSensible {
        categorie: CategorieAudit::Scolarite,
        code: "scolarite",
        libelle: "Structure, élèves, inscriptions et emploi du temps",
        reference: "architecture § 13.4",
        statut: StatutCouverture::Instrumentee,
        vague: "V1/V2",
        stories: "US-06-04 à US-09-03",
    },
    CategorieSensible {
        categorie: CategorieAudit::Presences,
        code: "presences",
        libelle: "Présences et synchronisation",
        reference: "FR-ATT, architecture § 10",
        statut: StatutCouverture::Instrumentee,
        vague: "V2/V4",
        stories: "US-10-01 à US-10-03, US-20-02, US-20-04",
    },
    CategorieSensible {
        categorie: CategorieAudit::Personnel,
        code: "personnel",
        libelle: "Personnel, contrats et affectations",
        reference: "FR-AUD-003",
        statut: StatutCouverture::Instrumentee,
        vague: "V2",
        stories: "US-08-01 à US-08-06",
    },
    CategorieSensible {
        categorie: CategorieAudit::DonneesSensibles,
        code: "donnees_sensibles",
        libelle: "Données médicales",
        reference: "US-18-04",
        statut: StatutCouverture::Instrumentee,
        vague: "V2",
        stories: "US-18-04",
    },
    CategorieSensible {
        categorie: CategorieAudit::Finances,
        code: "finances",
        libelle: "Taux, frais, remises et factures",
        reference: "FR-AUD-003 (configuration, annulation)",
        statut: StatutCouverture::Instrumentee,
        vague: "V3B",
        stories: "US-13-01, US-13-02, US-13-06, US-13-10",
    },
    CategorieSensible {
        categorie: CategorieAudit::Documents,
        code: "documents",
        libelle: "Documents et fichiers",
        reference: "architecture § 9.6",
        statut: StatutCouverture::Instrumentee,
        vague: "V1",
        stories: "US-15-01 à US-15-04",
    },
    CategorieSensible {
        categorie: CategorieAudit::Plateforme,
        code: "plateforme",
        libelle: "Abonnements, facturation SaaS et accès support",
        reference: "architecture § 6.5",
        statut: StatutCouverture::Instrumentee,
        vague: "V1/V3B",
        stories: "US-05-03 à US-05-06",
    },
];

pub const ACTION_LOGIN_SUCCEEDED: &str = "iam.login_succeeded";
pub const ACTION_LOGIN_FAILED: &str = "iam.login_failed";
pub const ACTION_SESSION_CREATED: &str = "iam.session_created";
pub const ACTION_SESSION_REVOKED: &str = "iam.session_revoked";
pub const ACTION_TENANT_SWITCH_REFUSED: &str = "iam.tenant_switch_refused";
pub const ACTION_EMAIL_VERIFICATION_SENT: &str = "iam.email_verification_sent";
pub const ACTION_EMAIL_VERIFIED: &str = "iam.email_verified";
pub const ACTION_PASSWORD_RESET_REQUESTED: &str = "iam.password_reset_requested";
pub const ACTION_PASSWORD_RESET_COMPLETED: &str = "iam.password_reset_completed";
pub const ACTION_PASSWORD_CHANGED: &str = "iam.password_changed";
pub const ACTION_MFA_ENROLLMENT_STARTED: &str = "iam.mfa_enrollment_started";
pub const ACTION_MFA_ENABLED: &str = "iam.mfa_enabled";
pub const ACTION_MFA_VERIFIED: &str = "iam.mfa_verified";
pub const ACTION_MFA_FAILED: &str = "iam.mfa_failed";
pub const ACTION_MFA_REPLACED: &str = "iam.mfa_replaced";
pub const ACTION_MFA_REPLACEMENT_AUTHORIZED: &str = "iam.mfa_replacement_authorized";
pub const ACTION_MFA_RECOVERY_CODES_RENEWED: &str = "iam.mfa_recovery_codes_renewed";
pub const ACTION_STEP_UP_GRANTED: &str = "iam.step_up_granted";
pub const ACTION_STEP_UP_FAILED: &str = "iam.step_up_failed";
pub const ACTION_USER_SESSIONS_REVOKED: &str = "iam.user_sessions_revoked";
pub const ACTION_INVITATION_CREATED: &str = "iam.invitation_created";
pub const ACTION_INVITATION_ACCEPTED: &str = "iam.invitation_accepted";
pub const ACTION_INVITATION_REVOKED: &str = "iam.invitation_revoked";
pub const ACTION_PRIVILEGE_ESCALATION_REFUSED: &str = "iam.privilege_escalation_refused";
pub const ACTION_ROLE_ASSIGNED: &str = "iam.role_assigned";
pub const ACTION_ROLE_REMOVED: &str = "iam.role_removed";
pub const ACTION_ASSIGNMENT_SCOPE_UPDATED: &str = "iam.assignment_scope_updated";
pub const ACTION_ROLE_CREATED: &str = "iam.role_created";
pub const ACTION_ROLE_UPDATED: &str = "iam.role_updated";
pub const ACTION_ROLE_SCOPE_UPDATED: &str = "iam.role_scope_updated";
pub const ACTION_ROLE_ACTIVATED: &str = "iam.role_activated";
pub const ACTION_ROLE_DEACTIVATED: &str = "iam.role_deactivated";
pub const ACTION_ROLE_DELETED: &str = "iam.role_deleted";
pub const ACTION_PLATFORM_ACCESS_GRANTED: &str = "iam.platform_access_granted";
pub const ACTION_PLATFORM_ACCESS_REVOKED: &str = "iam.platform_access_revoked";
pub const ACTION_USER_DEACTIVATED: &str = "iam.user_deactivated";
pub const ACTION_USER_ARCHIVED: &str = "iam.user_archived";
pub const ACTION_USER_REACTIVATED: &str = "iam.user_reactivated";
pub const ACTION_EDUCATION_LEVELS_UPDATED: &str = "tenant.education_levels_updated";
pub const ACTION_OWNERSHIP_UPDATED: &str = "tenant.ownership_updated";
pub const ACTION_TENANT_PROVISIONED: &str = "tenant.provisioned";
pub const ACTION_TENANT_ACTIVATED: &str = "tenant.activated";
pub const ACTION_TENANT_SUSPENDED: &str = "tenant.suspended";
pub const ACTION_TENANT_REACTIVATED: &str = "tenant.reactivated";
pub const ACTION_TENANT_ARCHIVED: &str = "tenant.archived";
pub const ACTION_APPLICATION_ACCEPTED: &str = "tenant.application_accepted";
pub const ACTION_APPLICATION_REFUSED: &str = "tenant.application_refused";
pub const ACTION_APPLICATION_HELD: &str = "tenant.application_held";
pub const ACTION_AUDIT_EXPORTED: &str = "audit.exported";

/// Description d'une action d'audit répertoriée : code écrit dans
/// `audit_events.action`, catégorie sensible, libellé et test de référence.
#[derive(Debug, Clone, Copy)]
pub struct ActionAudit {
    pub code: &'static str,
    pub categorie: CategorieAudit,
    pub libelle: &'static str,
    pub fichier_test: &'static str,
    pub test: &'static str,
}

/// Toutes les actions d'audit instrumentées. Toute nouvelle action sensible
/// doit être ajoutée ici avec son test et sa ligne dans le rapport.
pub const ACTIONS_AUDIT: &[ActionAudit] = &[
    ActionAudit {
        code: ACTION_LOGIN_SUCCEEDED,
        categorie: CategorieAudit::Authentification,
        libelle: "Connexion réussie",
        fichier_test: "backend/crates/socle/src/auth_tests.rs",
        test: "connexion_verifie_identifiants_et_audite_les_evenements",
    },
    ActionAudit {
        code: ACTION_LOGIN_FAILED,
        categorie: CategorieAudit::Authentification,
        libelle: "Tentative de connexion refusée",
        fichier_test: "backend/crates/socle/src/auth_tests.rs",
        test: "connexion_verifie_identifiants_et_audite_les_evenements",
    },
    ActionAudit {
        code: ACTION_SESSION_CREATED,
        categorie: CategorieAudit::Authentification,
        libelle: "Session ouverte",
        fichier_test: "backend/crates/socle/src/auth_session_tests.rs",
        test: "une_seule_appartenance_ouvre_le_tenant_et_emet_des_jetons_verifies",
    },
    ActionAudit {
        code: ACTION_SESSION_REVOKED,
        categorie: CategorieAudit::Authentification,
        libelle: "Session révoquée",
        fichier_test: "backend/crates/socle/src/auth_sessions_tests.rs",
        test: "la_revocation_prend_effet_immediatement_et_est_auditee",
    },
    ActionAudit {
        code: ACTION_TENANT_SWITCH_REFUSED,
        categorie: CategorieAudit::Authentification,
        libelle: "Bascule d'établissement refusée",
        fichier_test: "backend/crates/socle/src/auth_session_tests.rs",
        test: "bascule_d_etablissement_revoque_l_ancienne_session_et_refuse_les_tenants_non_autorises",
    },
    ActionAudit {
        code: ACTION_EMAIL_VERIFICATION_SENT,
        categorie: CategorieAudit::Authentification,
        libelle: "Envoi d'un e-mail de vérification",
        fichier_test: "backend/crates/socle/src/email_verification_tests.rs",
        test: "le_lien_de_verification_est_a_usage_unique_hashe_et_expirant",
    },
    ActionAudit {
        code: ACTION_EMAIL_VERIFIED,
        categorie: CategorieAudit::Authentification,
        libelle: "Adresse e-mail vérifiée",
        fichier_test: "backend/crates/socle/src/email_verification_tests.rs",
        test: "le_lien_de_verification_est_a_usage_unique_hashe_et_expirant",
    },
    ActionAudit {
        code: ACTION_PASSWORD_RESET_REQUESTED,
        categorie: CategorieAudit::Authentification,
        libelle: "Réinitialisation de mot de passe demandée",
        fichier_test: "backend/crates/socle/src/password_reset_tests.rs",
        test: "demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee",
    },
    ActionAudit {
        code: ACTION_PASSWORD_RESET_COMPLETED,
        categorie: CategorieAudit::Authentification,
        libelle: "Réinitialisation de mot de passe effectuée",
        fichier_test: "backend/crates/socle/src/password_reset_tests.rs",
        test: "demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee",
    },
    ActionAudit {
        code: ACTION_PASSWORD_CHANGED,
        categorie: CategorieAudit::Authentification,
        libelle: "Mot de passe changé",
        fichier_test: "backend/crates/socle/src/password_reset_tests.rs",
        test: "changer_son_mot_de_passe_ferme_les_autres_sessions_et_garde_celle_ci",
    },
    ActionAudit {
        code: ACTION_MFA_ENROLLMENT_STARTED,
        categorie: CategorieAudit::Authentification,
        libelle: "Enrôlement MFA démarré",
        fichier_test: "backend/crates/socle/src/mfa_tests.rs",
        test: "enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu",
    },
    ActionAudit {
        code: ACTION_MFA_ENABLED,
        categorie: CategorieAudit::Authentification,
        libelle: "MFA activée",
        fichier_test: "backend/crates/socle/src/mfa_tests.rs",
        test: "enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu",
    },
    ActionAudit {
        code: ACTION_MFA_VERIFIED,
        categorie: CategorieAudit::Authentification,
        libelle: "Défi MFA vérifié",
        fichier_test: "backend/crates/socle/src/mfa_tests.rs",
        test: "connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi",
    },
    ActionAudit {
        code: ACTION_MFA_FAILED,
        categorie: CategorieAudit::Authentification,
        libelle: "Défi MFA refusé",
        fichier_test: "backend/crates/socle/src/mfa_tests.rs",
        test: "connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi",
    },
    ActionAudit {
        code: ACTION_MFA_REPLACED,
        categorie: CategorieAudit::Authentification,
        libelle: "Second facteur remplacé",
        fichier_test: "backend/crates/socle/src/remplacement_mfa_tests.rs",
        test: "un_second_facteur_se_remplace_depuis_une_session_avec_un_code",
    },
    ActionAudit {
        code: ACTION_MFA_REPLACEMENT_AUTHORIZED,
        categorie: CategorieAudit::Authentification,
        libelle: "Remplacement du second facteur autorisé par la plateforme",
        fichier_test: "backend/crates/socle/src/remplacement_mfa_tests.rs",
        test: "le_support_autorise_un_remplacement_sans_rien_retirer",
    },
    ActionAudit {
        code: ACTION_MFA_RECOVERY_CODES_RENEWED,
        categorie: CategorieAudit::Authentification,
        libelle: "Codes de secours renouvelés",
        fichier_test: "backend/crates/socle/src/remplacement_mfa_tests.rs",
        test: "dix_nouveaux_codes_de_secours_demandent_un_code_et_annulent_les_anciens",
    },
    ActionAudit {
        code: ACTION_STEP_UP_GRANTED,
        categorie: CategorieAudit::Authentification,
        libelle: "Réauthentification renforcée accordée",
        fichier_test: "backend/crates/socle/src/mfa_tests.rs",
        test: "step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite",
    },
    ActionAudit {
        code: ACTION_STEP_UP_FAILED,
        categorie: CategorieAudit::Authentification,
        libelle: "Réauthentification renforcée refusée",
        fichier_test: "backend/crates/socle/src/mfa_tests.rs",
        test: "step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite",
    },
    ActionAudit {
        code: ACTION_USER_SESSIONS_REVOKED,
        categorie: CategorieAudit::Authentification,
        libelle: "Sessions d'un membre révoquées",
        fichier_test: "backend/crates/socle/src/utilisateurs_tests.rs",
        test: "cycle_de_vie_utilisateur_desactive_archive_et_audite",
    },
    ActionAudit {
        code: ACTION_INVITATION_CREATED,
        categorie: CategorieAudit::Invitations,
        libelle: "Invitation créée",
        fichier_test: "backend/crates/socle/src/iam_tests.rs",
        test: "invitation_et_activation_respectent_les_regles_iam",
    },
    ActionAudit {
        code: ACTION_INVITATION_ACCEPTED,
        categorie: CategorieAudit::Invitations,
        libelle: "Invitation acceptée",
        fichier_test: "backend/crates/socle/src/attributions_roles_tests.rs",
        test: "niveaux_d_enseignement_et_acceptation_d_invitation",
    },
    ActionAudit {
        code: ACTION_INVITATION_REVOKED,
        categorie: CategorieAudit::Invitations,
        libelle: "Invitation annulée ou remplacée",
        fichier_test: "backend/crates/socle/src/invitations_tests.rs",
        test: "une_invitation_partie_a_une_mauvaise_adresse_s_annule",
    },
    ActionAudit {
        code: ACTION_PRIVILEGE_ESCALATION_REFUSED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Tentative d'escalade de privilèges refusée",
        fichier_test: "backend/crates/socle/src/attributions_roles_tests.rs",
        test: "regles_d_attribution_et_anti_escalade",
    },
    ActionAudit {
        code: ACTION_ROLE_ASSIGNED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Rôle attribué à un membre",
        fichier_test: "backend/crates/socle/src/attributions_roles_tests.rs",
        test: "attribution_et_retrait_de_role_effectifs_immediatement_et_audites",
    },
    ActionAudit {
        code: ACTION_ROLE_REMOVED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Rôle retiré à un membre",
        fichier_test: "backend/crates/socle/src/attributions_roles_tests.rs",
        test: "attribution_et_retrait_de_role_effectifs_immediatement_et_audites",
    },
    ActionAudit {
        code: ACTION_ASSIGNMENT_SCOPE_UPDATED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Portée d'un rôle attribué changée",
        fichier_test: "backend/crates/socle/src/attributions_portees_tests.rs",
        test: "la_portee_d_un_role_attribue_change_sans_le_retirer",
    },
    ActionAudit {
        code: ACTION_ROLE_CREATED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Rôle personnalisé créé",
        fichier_test: "backend/crates/socle/src/roles_personnalises_tests.rs",
        test: "la_modification_et_les_basculements_sont_audites",
    },
    ActionAudit {
        code: ACTION_ROLE_UPDATED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Rôle personnalisé modifié (permissions, nom, portées)",
        fichier_test: "backend/crates/socle/src/roles_personnalises_tests.rs",
        test: "la_modification_et_les_basculements_sont_audites",
    },
    ActionAudit {
        code: ACTION_ROLE_SCOPE_UPDATED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Portées d'un rôle personnalisé modifiées",
        fichier_test: "backend/crates/socle/src/roles_personnalises_tests.rs",
        test: "les_modifications_de_portee_sont_auditees_et_contraintes_en_base",
    },
    ActionAudit {
        code: ACTION_ROLE_ACTIVATED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Rôle personnalisé activé",
        fichier_test: "backend/crates/socle/src/roles_personnalises_tests.rs",
        test: "la_modification_et_les_basculements_sont_audites",
    },
    ActionAudit {
        code: ACTION_ROLE_DEACTIVATED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Rôle personnalisé désactivé",
        fichier_test: "backend/crates/socle/src/roles_personnalises_tests.rs",
        test: "la_modification_et_les_basculements_sont_audites",
    },
    ActionAudit {
        code: ACTION_ROLE_DELETED,
        categorie: CategorieAudit::SuppressionArchivage,
        libelle: "Rôle personnalisé supprimé",
        fichier_test: "backend/crates/socle/src/roles_personnalises_tests.rs",
        test: "les_modifications_de_portee_sont_auditees_et_contraintes_en_base",
    },
    ActionAudit {
        code: ACTION_USER_DEACTIVATED,
        categorie: CategorieAudit::SuppressionArchivage,
        libelle: "Membre désactivé",
        fichier_test: "backend/crates/socle/src/utilisateurs_tests.rs",
        test: "cycle_de_vie_utilisateur_desactive_archive_et_audite",
    },
    ActionAudit {
        code: ACTION_USER_ARCHIVED,
        categorie: CategorieAudit::SuppressionArchivage,
        libelle: "Membre archivé",
        fichier_test: "backend/crates/socle/src/utilisateurs_tests.rs",
        test: "cycle_de_vie_utilisateur_desactive_archive_et_audite",
    },
    ActionAudit {
        code: ACTION_USER_REACTIVATED,
        categorie: CategorieAudit::SuppressionArchivage,
        libelle: "Compte réactivé",
        fichier_test: "backend/crates/socle/src/reactivation_tests.rs",
        test: "un_compte_archive_se_rouvre_avec_les_seuls_roles_choisis",
    },
    ActionAudit {
        code: ACTION_OWNERSHIP_UPDATED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Statut de l'école modifié (privée, conventionnée, publique)",
        fichier_test: "backend/crates/socle/src/attributions_portees_tests.rs",
        test: "le_promoteur_ne_se_donne_que_dans_une_ecole_privee",
    },
    ActionAudit {
        code: ACTION_EDUCATION_LEVELS_UPDATED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Niveaux d'enseignement de l'établissement modifiés",
        fichier_test: "backend/crates/socle/src/attributions_roles_tests.rs",
        test: "niveaux_d_enseignement_et_acceptation_d_invitation",
    },
    ActionAudit {
        code: ACTION_PLATFORM_ACCESS_GRANTED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Accès à la plateforme donné",
        fichier_test: "backend/crates/worker/tests/compte_plateforme.rs",
        test: "le_premier_compte_de_la_plateforme_se_cree_sans_mot_de_passe",
    },
    ActionAudit {
        code: ACTION_PLATFORM_ACCESS_REVOKED,
        categorie: CategorieAudit::RolesPermissions,
        libelle: "Accès à la plateforme retiré",
        fichier_test: "backend/crates/worker/tests/compte_plateforme.rs",
        test: "le_premier_compte_de_la_plateforme_se_cree_sans_mot_de_passe",
    },
    ActionAudit {
        code: ACTION_TENANT_PROVISIONED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Tenant provisionné en état de configuration",
        fichier_test: "backend/crates/socle/src/plateforme_tests.rs",
        test: "provisionnement_tenant_et_administrateur_initial_audites_et_isoles",
    },
    ActionAudit {
        code: ACTION_TENANT_ACTIVATED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Tenant activé",
        fichier_test: "backend/crates/socle/src/plateforme_tests.rs",
        test: "cycle_de_vie_tenant_suspend_reactivation_archivage_audites",
    },
    ActionAudit {
        code: ACTION_TENANT_SUSPENDED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Tenant suspendu et sessions actives révoquées",
        fichier_test: "backend/crates/socle/src/plateforme_tests.rs",
        test: "cycle_de_vie_tenant_suspend_reactivation_archivage_audites",
    },
    ActionAudit {
        code: ACTION_TENANT_REACTIVATED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Tenant réactivé",
        fichier_test: "backend/crates/socle/src/plateforme_tests.rs",
        test: "cycle_de_vie_tenant_suspend_reactivation_archivage_audites",
    },
    ActionAudit {
        code: ACTION_TENANT_ARCHIVED,
        categorie: CategorieAudit::SuppressionArchivage,
        libelle: "Tenant archivé (écritures interdites, données conservées)",
        fichier_test: "backend/crates/socle/src/plateforme_tests.rs",
        test: "cycle_de_vie_tenant_suspend_reactivation_archivage_audites",
    },
    ActionAudit {
        code: ACTION_APPLICATION_ACCEPTED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Demande d'inscription d'une école acceptée",
        fichier_test: "backend/crates/socle/src/demandes_tests.rs",
        test: "accepter_cree_l_ecole_et_invite_son_responsable_en_une_fois",
    },
    ActionAudit {
        code: ACTION_APPLICATION_REFUSED,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Demande d'inscription d'une école refusée",
        fichier_test: "backend/crates/socle/src/demandes_tests.rs",
        test: "refuser_ou_mettre_en_attente_se_motive_se_confirme_et_se_dit",
    },
    ActionAudit {
        code: ACTION_APPLICATION_HELD,
        categorie: CategorieAudit::ConfigurationSensible,
        libelle: "Demande d'inscription d'une école mise en attente",
        fichier_test: "backend/crates/socle/src/demandes_tests.rs",
        test: "refuser_ou_mettre_en_attente_se_motive_se_confirme_et_se_dit",
    },
    ActionAudit {
        code: ACTION_AUDIT_EXPORTED,
        categorie: CategorieAudit::JournalAudit,
        libelle: "Export du journal d'audit",
        fichier_test: "backend/crates/socle/src/audit_tests.rs",
        test: "journal_d_audit_filtre_par_tenant_et_permission_et_export_audite",
    },
];

/// Retourne `true` si le code d'action appartient à la matrice déclarée.
pub fn est_action_repertoriee(code: &str) -> bool {
    ACTIONS_AUDIT.iter().any(|action| action.code == code)
        || crate::audit_modules::est_action_de_module(code)
}

/// Refuse une action non répertoriée : une action sensible écrite sans
/// passage par la matrice (US-18-02) ne doit jamais atteindre le journal.
pub fn verifier_action(code: &str) -> Result<(), String> {
    if est_action_repertoriee(code) {
        Ok(())
    } else {
        Err(format!(
            "Action d'audit non répertoriée dans la matrice US-18-02 : {code}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    const RAPPORT_MD: &str =
        include_str!("../../../../docs/security/matrice-audit-actions-sensibles.md");
    const RACINE_API: &str = env!("CARGO_MANIFEST_DIR");
    const FICHIER_MATRICE: &str = "audit_matrice.rs";

    /// Chaînes de domaine `iam.*`/`tenant.*`/`audit.*` qui ne sont pas des
    /// actions d'audit (permissions du catalogue RBAC lues dans le code).
    const CODES_NON_ACTION: &[&str] = &[
        "audit.read",
        "tenant.settings.read",
        "tenant.settings.update",
    ];

    fn racine_depot() -> PathBuf {
        Path::new(RACINE_API)
            .ancestors()
            .nth(3)
            .expect("racine du dépôt")
            .to_path_buf()
    }

    fn collecter_fichiers_rust(dossier: &Path, resultat: &mut Vec<PathBuf>) {
        let entrees = std::fs::read_dir(dossier).expect("lecture du dossier source");
        for entree in entrees {
            let chemin = entree.expect("entrée de dossier").path();
            if chemin.is_dir() {
                collecter_fichiers_rust(&chemin, resultat);
            } else if chemin
                .extension()
                .is_some_and(|extension| extension == "rs")
            {
                resultat.push(chemin);
            }
        }
    }

    fn est_code_action(candidat: &str) -> bool {
        if CODES_NON_ACTION.contains(&candidat) {
            return false;
        }
        let mut segments = candidat.split('.');
        let Some(domaine) = segments.next() else {
            return false;
        };
        if !matches!(domaine, "iam" | "tenant" | "audit") {
            return false;
        }
        let reste: Vec<&str> = segments.collect();
        !reste.is_empty()
            && reste.iter().all(|segment| {
                !segment.is_empty()
                    && segment
                        .bytes()
                        .next()
                        .is_some_and(|b| b.is_ascii_lowercase())
                    && segment
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            })
    }

    /// Extrait les littéraux chaîne du code Rust (hors commentaires) qui
    /// ressemblent à un code d'action d'audit.
    fn extraire_actions_depuis_source(source: &str) -> Vec<String> {
        let octets = source.as_bytes();
        let mut index = 0usize;
        let mut actions = Vec::new();
        while index < octets.len() {
            match octets[index] {
                b'/' if index + 1 < octets.len() && octets[index + 1] == b'/' => {
                    while index < octets.len() && octets[index] != b'\n' {
                        index += 1;
                    }
                }
                b'/' if index + 1 < octets.len() && octets[index + 1] == b'*' => {
                    let mut profondeur = 1usize;
                    index += 2;
                    while index < octets.len() && profondeur > 0 {
                        if index + 1 < octets.len()
                            && octets[index] == b'/'
                            && octets[index + 1] == b'*'
                        {
                            profondeur += 1;
                            index += 2;
                        } else if index + 1 < octets.len()
                            && octets[index] == b'*'
                            && octets[index + 1] == b'/'
                        {
                            profondeur -= 1;
                            index += 2;
                        } else {
                            index += 1;
                        }
                    }
                }
                b'"' => {
                    index += 1;
                    let mut litteral = String::new();
                    while index < octets.len() && octets[index] != b'"' {
                        if octets[index] == b'\\' && index + 1 < octets.len() {
                            litteral.push(octets[index + 1] as char);
                            index += 2;
                        } else {
                            litteral.push(octets[index] as char);
                            index += 1;
                        }
                    }
                    index += 1;
                    if est_code_action(&litteral) {
                        actions.push(litteral);
                    }
                }
                b'\'' => {
                    // Littéral de caractère `'x'` ou `'\n'` : sauté ; une
                    // durée de vie (`'static`) avance simplement d'un octet.
                    if index + 2 < octets.len() && octets[index + 2] == b'\'' {
                        index += 3;
                    } else if index + 1 < octets.len() && octets[index + 1] == b'\\' {
                        index += 2;
                        while index < octets.len() && octets[index] != b'\'' {
                            index += 1;
                        }
                        index += 1;
                    } else {
                        index += 1;
                    }
                }
                _ => index += 1,
            }
        }
        actions
    }

    #[test]
    fn toute_action_ecrite_dans_le_code_est_repertoriee_dans_la_matrice() {
        let dossier_source = Path::new(RACINE_API).join("src");
        let mut fichiers = Vec::new();
        collecter_fichiers_rust(&dossier_source, &mut fichiers);
        let racine = racine_depot();
        let mut hors_matrice = 0usize;
        let mut manquantes = BTreeSet::new();
        for fichier in &fichiers {
            if fichier.file_name().and_then(|nom| nom.to_str()) == Some(FICHIER_MATRICE) {
                continue;
            }
            let relatif = fichier
                .strip_prefix(&racine)
                .unwrap_or(fichier)
                .display()
                .to_string()
                .replace('\\', "/");
            let source = std::fs::read_to_string(fichier).expect("lecture du fichier source");
            for action in extraire_actions_depuis_source(&source) {
                hors_matrice += 1;
                if !est_action_repertoriee(&action) {
                    manquantes.insert(format!("{relatif} : {action}"));
                }
            }
        }
        assert!(
            hors_matrice > 0,
            "aucune action détectée dans le code source : le scanner est cassé"
        );
        assert!(
            manquantes.is_empty(),
            "Actions d'audit absentes de la matrice (audit_matrice.rs::ACTIONS_AUDIT) : {manquantes:?}"
        );
    }

    #[test]
    fn le_scanner_detecte_une_action_non_repertoriee_et_ignore_les_commentaires() {
        let source = r##"
            // "iam.commentee"
            /* "tenant.dans_bloc" */
            let a = "iam.nouvelle_action";
            let b = r#"tenant.autre_action"#;
            let c = "audit.read";
            let d = "texte.ordinaire";
        "##;
        let actions = extraire_actions_depuis_source(source);
        assert_eq!(
            actions,
            vec![
                "iam.nouvelle_action".to_string(),
                "tenant.autre_action".to_string()
            ]
        );
    }

    #[test]
    fn le_rapport_de_couverture_reference_chaque_action_et_categorie() {
        for action in ACTIONS_AUDIT {
            assert!(
                !action.code.is_empty() && RAPPORT_MD.contains(action.code),
                "action absente du rapport de couverture : {}",
                action.code
            );
            assert!(
                RAPPORT_MD.contains(action.fichier_test),
                "fichier de test absent du rapport de couverture : {}",
                action.fichier_test
            );
        }
        for categorie in CATEGORIES_SENSIBLES {
            assert!(
                RAPPORT_MD.contains(categorie.code),
                "catégorie absente du rapport de couverture : {}",
                categorie.code
            );
            assert!(
                RAPPORT_MD.contains(categorie.libelle),
                "libellé de catégorie absent du rapport de couverture : {}",
                categorie.libelle
            );
            assert!(
                !categorie.vague.is_empty() && RAPPORT_MD.contains(categorie.vague),
                "vague absente du rapport de couverture : {}",
                categorie.vague
            );
        }
    }

    #[test]
    fn chaque_action_de_la_matrice_est_couverte_par_un_test_existant() {
        let racine = racine_depot();
        for action in ACTIONS_AUDIT {
            assert!(
                !action.test.is_empty(),
                "aucun test déclaré pour l'action {}",
                action.code
            );
            let chemin = racine.join(action.fichier_test);
            let source = std::fs::read_to_string(&chemin).unwrap_or_else(|erreur| {
                panic!(
                    "fichier de test introuvable pour {} : {} ({erreur})",
                    action.code, action.fichier_test
                )
            });
            let signature = format!("fn {}(", action.test);
            let debut = source.find(&signature).unwrap_or_else(|| {
                panic!(
                    "fonction de test introuvable pour {} : {} dans {}",
                    action.code, action.test, action.fichier_test
                )
            });
            let reste = &source[debut..];
            let fin = reste
                .find("\n}\n")
                .map(|position| position + 3)
                .unwrap_or(reste.len());
            let corps = &reste[..fin];
            assert!(
                corps.contains(action.code),
                "l'action {} n'est pas vérifiée dans {}::{}",
                action.code,
                action.fichier_test,
                action.test
            );
        }
    }

    #[test]
    fn le_registre_et_les_categories_sensibles_sont_coherents() {
        let mut codes = BTreeSet::new();
        for action in ACTIONS_AUDIT {
            assert!(
                est_code_action(action.code),
                "code d'action invalide : {}",
                action.code
            );
            assert!(
                codes.insert(action.code),
                "action en double : {}",
                action.code
            );
            assert!(
                !action.libelle.is_empty(),
                "libellé manquant pour {}",
                action.code
            );
            assert!(
                CATEGORIES_SENSIBLES
                    .iter()
                    .any(|categorie| categorie.categorie == action.categorie),
                "catégorie non déclarée pour {}",
                action.code
            );
        }
        let mut categories = BTreeSet::new();
        for categorie in CATEGORIES_SENSIBLES {
            assert!(
                categories.insert(categorie.code),
                "catégorie en double : {}",
                categorie.code
            );
            let instrumentee = ACTIONS_AUDIT
                .iter()
                .any(|action| action.categorie == categorie.categorie)
                || crate::audit_modules::ACTIONS_MODULES
                    .iter()
                    .any(|module| module.categorie == categorie.categorie);
            match categorie.statut {
                StatutCouverture::Instrumentee => assert!(
                    instrumentee,
                    "catégorie instrumentée sans action déclarée : {}",
                    categorie.code
                ),
                StatutCouverture::Prevue => assert!(
                    !instrumentee,
                    "catégorie prévue mais actions déjà déclarées (mettre à jour son statut) : {}",
                    categorie.code
                ),
            }
        }
        for categorie in [
            CategorieAudit::Authentification,
            CategorieAudit::Invitations,
            CategorieAudit::RolesPermissions,
            CategorieAudit::SuppressionArchivage,
            CategorieAudit::ConfigurationSensible,
            CategorieAudit::JournalAudit,
            CategorieAudit::Notes,
            CategorieAudit::Paiements,
            CategorieAudit::Remboursements,
            CategorieAudit::Salaires,
            CategorieAudit::Publications,
        ] {
            assert!(
                CATEGORIES_SENSIBLES
                    .iter()
                    .any(|entree| entree.categorie == categorie),
                "catégorie absente de CATEGORIES_SENSIBLES : {categorie:?}"
            );
        }
    }

    #[test]
    fn une_action_non_repertoriee_est_refusee() {
        for action in ACTIONS_AUDIT {
            assert!(
                verifier_action(action.code).is_ok(),
                "action répertoriée refusée : {}",
                action.code
            );
        }
        let erreur = verifier_action("iam.action_inconnue").expect_err("action inconnue refusée");
        assert!(erreur.contains("iam.action_inconnue"), "{erreur}");
        assert!(!est_action_repertoriee("tenant.action_inconnue"));
    }

    fn fichiers_des_modules(sous_dossier: &str) -> Vec<(String, PathBuf)> {
        let crates = racine_depot().join("backend").join("crates");
        let mut fichiers = Vec::new();
        for entree in std::fs::read_dir(crates).expect("lecture des crates") {
            let chemin = entree.expect("crate").path();
            let nom = chemin
                .file_name()
                .and_then(|nom| nom.to_str())
                .unwrap_or_default()
                .to_string();
            let dossier = chemin.join(sous_dossier);
            if nom.starts_with("module-") && dossier.is_dir() {
                let mut trouves = Vec::new();
                collecter_fichiers_rust(&dossier, &mut trouves);
                fichiers.extend(trouves.into_iter().map(|fichier| (nom.clone(), fichier)));
            }
        }
        fichiers
    }

    /// Premier argument littéral de chaque appel `auditer(…)`.
    fn actions_auditees(source: &str) -> Vec<String> {
        source
            .split("auditer(")
            .skip(1)
            .filter_map(|suite| suite.trim_start().strip_prefix('"'))
            .filter_map(|suite| suite.split('"').next())
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn toute_action_auditee_par_un_module_est_declaree() {
        let inconnues: Vec<String> = fichiers_des_modules("src")
            .into_iter()
            .flat_map(|(module, fichier)| {
                let source = std::fs::read_to_string(fichier).expect("source");
                actions_auditees(&source)
                    .into_iter()
                    .filter(|action| !est_action_repertoriee(action))
                    .map(move |action| format!("{module} : {action}"))
            })
            .collect();
        assert!(
            inconnues.is_empty(),
            "actions absentes de audit_modules.rs : {inconnues:?}"
        );
    }

    #[test]
    fn chaque_action_de_module_est_exercee_par_ses_tests_et_documentee() {
        let tests = fichiers_des_modules("tests")
            .into_iter()
            .map(|(module, fichier)| (module, std::fs::read_to_string(fichier).expect("test")))
            .collect::<Vec<_>>();
        let mut manquantes = Vec::new();
        for module in crate::audit_modules::ACTIONS_MODULES {
            for (code, libelle) in module.actions {
                let motif = format!("\"{code}\"");
                if !tests
                    .iter()
                    .any(|(nom, source)| nom == module.module && source.contains(&motif))
                {
                    manquantes.push(format!("{} : {code} (test)", module.module));
                }
                if !RAPPORT_MD.contains(code) || !RAPPORT_MD.contains(libelle) {
                    manquantes.push(format!("{} : {code} (rapport)", module.module));
                }
            }
        }
        assert!(
            manquantes.is_empty(),
            "actions non couvertes : {manquantes:#?}"
        );
    }
}
