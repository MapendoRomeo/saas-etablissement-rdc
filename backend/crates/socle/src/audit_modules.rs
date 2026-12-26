//! Actions d'audit des modules métier (US-18-02). Complète
//! [`crate::audit_matrice::ACTIONS_AUDIT`], qui couvre le socle.
//!
//! `ecrire_evenement` refuse toute action absente de ces deux registres. Un
//! test vérifie que chaque action est exercée par les tests du module cité.

use crate::audit_matrice::CategorieAudit;

/// Actions d'un module pour une catégorie : `(code, libellé)`.
pub struct ActionsModule {
    /// Crate du module, dont le dossier `tests/` couvre ces actions.
    pub module: &'static str,
    pub categorie: CategorieAudit,
    pub actions: &'static [(&'static str, &'static str)],
}

pub const ACTIONS_MODULES: &[ActionsModule] = &[
    ActionsModule {
        module: "module-tenant",
        categorie: CategorieAudit::ConfigurationSensible,
        actions: &[
            ("school.updated", "Identité de l'école modifiée"),
            ("school.logo_updated", "Logo de l'école modifié"),
            ("school.signature_updated", "Signature de l'école modifiée"),
            ("campus.created", "Campus créé"),
            ("campus.updated", "Campus modifié"),
            ("academic_year.created", "Année scolaire créée"),
            ("academic_year.updated", "Année scolaire modifiée"),
            ("academic_year.activated", "Année scolaire activée"),
            ("academic_year.closed", "Année scolaire clôturée"),
            ("academic_year.reopened", "Année scolaire rouverte"),
            ("period.created", "Période créée"),
            ("period.updated", "Période modifiée"),
            ("period.deleted", "Période supprimée"),
            ("period.status_changed", "Statut de période changé"),
            ("numbering.updated", "Numérotation modifiée"),
        ],
    },
    ActionsModule {
        module: "module-academic",
        categorie: CategorieAudit::Scolarite,
        actions: &[
            (
                "academic.structure_initialized",
                "Structure pédagogique initialisée",
            ),
            ("academic.cycle_saved", "Cycle enregistré"),
            ("academic.grade_saved", "Grade enregistré"),
            ("academic.section_saved", "Section enregistrée"),
            ("academic.class_created", "Classe créée"),
            ("academic.class_updated", "Classe modifiée"),
            ("academic.class_archived", "Classe archivée"),
            (
                "academic.class_settings_saved",
                "Règles des classes enregistrées",
            ),
            ("academic.subject_saved", "Matière enregistrée"),
            ("academic.offering_saved", "Offre de matière enregistrée"),
            ("academic.offering_removed", "Offre de matière retirée"),
            ("academic.class_subject_saved", "Cours de classe enregistré"),
            (
                "academic.class_subject_deactivated",
                "Cours de classe désactivé",
            ),
        ],
    },
    ActionsModule {
        module: "module-people",
        categorie: CategorieAudit::Scolarite,
        actions: &[
            ("student.created", "Élève créé"),
            ("student.updated", "Élève modifié"),
            ("student.archived", "Élève archivé"),
            ("student.restored", "Élève restauré"),
            ("student.photo_updated", "Photo d'un élève modifiée"),
            ("student.duplicate_dismissed", "Doublon possible écarté"),
            (
                "student.duplicate_restored",
                "Doublon possible remis à vérifier",
            ),
            ("student.removed", "Élève retiré, son import est annulé"),
            ("student_import.deposited", "Fichier d'élèves déposé"),
            ("student_import.abandoned", "Fichier d'élèves abandonné"),
            ("student_import.confirmed", "Élèves importés"),
            ("student_import.cancelled", "Import d'élèves annulé"),
            ("guardian.created", "Tuteur créé"),
            ("guardian.updated", "Tuteur modifié"),
            ("guardian.linked", "Tuteur lié à un élève"),
            ("guardian.unlinked", "Lien tuteur-élève terminé"),
            ("guardian.verified", "Lien tuteur-élève vérifié"),
            ("person.account_linked", "Personne rattachée à un compte"),
            ("student_category.saved", "Catégorie d'élèves enregistrée"),
            ("enrollment.created", "Inscription créée"),
            ("enrollment.draft_created", "Préinscription créée"),
            ("enrollment.confirmed", "Préinscription confirmée"),
            ("enrollment.abandoned", "Préinscription abandonnée"),
            ("enrollment.class_changed", "Changement de classe"),
            ("enrollment.transferred", "Élève transféré"),
            ("enrollment.withdrawn", "Inscription retirée"),
            ("enrollment.completed", "Inscription terminée"),
        ],
    },
    ActionsModule {
        module: "module-people",
        categorie: CategorieAudit::DonneesSensibles,
        actions: &[
            ("student.medical_read", "Dossier médical consulté"),
            ("student.medical_updated", "Dossier médical modifié"),
        ],
    },
    ActionsModule {
        module: "module-staff",
        categorie: CategorieAudit::Personnel,
        actions: &[
            ("employee.created", "Employé créé"),
            ("employee.updated", "Employé modifié"),
            ("employee.status_changed", "Statut d'employé changé"),
            ("employee.archived", "Employé archivé"),
            ("teacher.saved", "Profil enseignant enregistré"),
            ("contract_type.saved", "Type de contrat enregistré"),
            ("contract.created", "Contrat créé"),
            ("contract.updated", "Contrat modifié"),
            ("contract.activated", "Contrat activé"),
            ("contract.ended", "Contrat terminé"),
            ("assignment.homeroom_set", "Titulaire désigné"),
            ("assignment.homeroom_ended", "Titulariat terminé"),
            ("assignment.course_set", "Cours affecté"),
            ("assignment.course_ended", "Affectation terminée"),
            ("assignment.replaced", "Remplaçant désigné"),
            ("assignment.replacement_stopped", "Remplacement arrêté"),
            ("person.contact_updated", "Coordonnées modifiées"),
        ],
    },
    ActionsModule {
        module: "module-staff",
        categorie: CategorieAudit::Salaires,
        actions: &[("salary.revised", "Salaire révisé")],
    },
    ActionsModule {
        module: "module-timetable",
        categorie: CategorieAudit::Scolarite,
        actions: &[
            ("room.saved", "Salle enregistrée"),
            ("time_slot.saved", "Créneau enregistré"),
            ("time_slot.deleted", "Créneau supprimé"),
            ("timetable.entry_saved", "Cours planifié"),
            (
                "timetable.entry_deleted",
                "Cours retiré de l'emploi du temps",
            ),
            ("timetable.published", "Emploi du temps publié"),
            (
                "timetable.settings_saved",
                "Règle des heures prévues enregistrée",
            ),
        ],
    },
    ActionsModule {
        module: "module-attendance",
        categorie: CategorieAudit::Presences,
        actions: &[
            ("attendance.session_opened", "Appel ouvert"),
            ("attendance.recorded", "Présences saisies"),
            ("attendance.submitted", "Appel validé"),
            ("attendance.corrected", "Présence corrigée"),
            (
                "attendance.conflict_detected",
                "Deux saisies différentes à l'appel",
            ),
            ("attendance.conflict_resolved", "Conflit d'appel tranché"),
            ("attendance.locked", "Feuille d'appel verrouillée"),
            ("attendance.justification_submitted", "Justificatif déposé"),
            ("attendance.justification_reviewed", "Justificatif traité"),
        ],
    },
    ActionsModule {
        module: "module-assessment",
        categorie: CategorieAudit::Notes,
        actions: &[
            (
                "grading.category_saved",
                "Catégorie d'évaluation enregistrée",
            ),
            ("grading.scheme_saved", "Barème enregistré"),
            ("grading.appreciation_saved", "Appréciations enregistrées"),
            (
                "grading.decision_rule_saved",
                "Règle de décision enregistrée",
            ),
            ("evaluation.created", "Évaluation créée"),
            ("evaluation.updated", "Évaluation modifiée"),
            ("evaluation.deleted", "Évaluation supprimée"),
            ("evaluation.published", "Notes publiées"),
            ("evaluation.hidden", "Notes masquées aux familles"),
            ("evaluation.shown", "Notes montrées de nouveau aux familles"),
            (
                "evaluation.reminded",
                "Enseignant relancé pour des notes manquantes",
            ),
            ("mark.recorded", "Notes saisies"),
            ("mark.corrected", "Note corrigée"),
            ("result.computed", "Résultats calculés"),
        ],
    },
    ActionsModule {
        module: "module-reportcard",
        categorie: CategorieAudit::Publications,
        actions: &[
            ("reportcard.template_saved", "Modèle de bulletin enregistré"),
            ("reportcard.generated", "Bulletins générés"),
            ("reportcard.reviewed", "Bulletin contrôlé"),
            ("reportcard.published", "Bulletins publiés"),
            ("reportcard.amended", "Bulletin corrigé par avenant"),
            ("reportcard.viewed", "Bulletin consulté à l'écran"),
            ("reportcard.downloaded", "Bulletin téléchargé"),
            ("reportcard.appraised", "Conduite et application saisies"),
        ],
    },
    ActionsModule {
        module: "module-finance",
        categorie: CategorieAudit::Finances,
        actions: &[
            ("exchange_rate.entered", "Taux de change saisi"),
            ("exchange_rate.validated", "Taux de change validé"),
            ("fee.created", "Frais créé"),
            ("fee.updated", "Frais modifié"),
            ("fee.archived", "Frais archivé"),
            ("discount.requested", "Remise demandée"),
            ("discount.approved", "Remise approuvée"),
            ("discount.rejected", "Remise refusée"),
            ("invoice.created", "Facture créée"),
            ("invoice.issued", "Facture émise"),
            ("invoice.voided", "Facture annulée"),
            ("invoice.downloaded", "Facture téléchargée"),
            ("credit_note.issued", "Avoir émis"),
            ("credit_note.downloaded", "Avoir téléchargé"),
            ("payment_plan.granted", "Échéancier accordé"),
            ("payment_plan.removed", "Échéancier retiré"),
            ("invoice.reminded", "Facture relancée"),
            ("balances.exported", "Impayés exportés"),
            ("finance_settings.saved", "Règles financières enregistrées"),
        ],
    },
    ActionsModule {
        module: "module-cash",
        categorie: CategorieAudit::Paiements,
        actions: &[
            ("payment_method.saved", "Mode de paiement enregistré"),
            ("cash_register.saved", "Caisse enregistrée"),
            ("cash_session.opened", "Caisse ouverte"),
            ("cash_session.closed", "Caisse clôturée"),
            ("payment.recorded", "Paiement encaissé"),
            ("payment.reversed", "Paiement annulé"),
            ("expense_category.saved", "Catégorie de dépense enregistrée"),
            ("expense.created", "Dépense créée"),
            ("expense.submitted", "Dépense soumise"),
            ("expense.first_approved", "Premier accord sur une dépense"),
            ("expense.approved", "Dépense approuvée"),
            ("expense.rejected", "Dépense refusée"),
            ("expense.paid", "Dépense payée"),
            ("receipt.downloaded", "Reçu téléchargé"),
            ("expense.updated", "Dépense modifiée"),
            ("expense.reversed", "Dépense contre-passée"),
            ("credit.allocated", "Crédit affecté à des factures"),
        ],
    },
    ActionsModule {
        module: "module-cash",
        categorie: CategorieAudit::Remboursements,
        actions: &[
            ("refund.requested", "Remboursement demandé"),
            ("refund.approved", "Remboursement approuvé"),
            ("refund.rejected", "Remboursement refusé"),
            ("refund.paid", "Remboursement versé"),
        ],
    },
    ActionsModule {
        module: "module-payroll",
        categorie: CategorieAudit::Salaires,
        actions: &[
            ("payroll.component_saved", "Rubrique de paie enregistrée"),
            (
                "payroll.contract_component_saved",
                "Rubrique de contrat enregistrée",
            ),
            ("payroll.advance_requested", "Avance demandée"),
            ("payroll.advance_approved", "Avance approuvée"),
            ("payroll.advance_cancelled", "Avance annulée"),
            ("payroll.advance_repaid", "Avance remboursée"),
            ("payroll.variable_saved", "Absence ou heures enregistrées"),
            ("payroll.variable_deleted", "Absence ou heures retirées"),
            ("payroll.run_created", "Cycle de paie créé"),
            ("payroll.run_calculated", "Paie calculée"),
            ("payroll.run_approved", "Paie approuvée"),
            ("payroll.run_paid", "Paie versée"),
            ("payroll.run_closed", "Paie clôturée"),
            ("payroll.run_cancelled", "Cycle de paie annulé"),
            ("payroll.payslip_paid", "Salaire versé"),
            (
                "payroll.payslip_payment_failed",
                "Virement de salaire non abouti",
            ),
            ("payslip.downloaded", "Fiche de paie téléchargée"),
        ],
    },
    ActionsModule {
        module: "module-document",
        categorie: CategorieAudit::Documents,
        actions: &[
            ("document.upload_requested", "Téléversement demandé"),
            ("document.uploaded", "Document reçu"),
            ("document.scanned", "Document analysé"),
            ("document.downloaded", "Document téléchargé"),
            ("document.deleted", "Document supprimé"),
            ("document.purged", "Fichier supprimé effacé du stockage"),
        ],
    },
    ActionsModule {
        module: "module-notification",
        categorie: CategorieAudit::Publications,
        actions: &[
            ("notification.sent", "Annonce envoyée"),
            (
                "notification.preferences_updated",
                "Préférences de notification modifiées",
            ),
            (
                "notification.device_registered",
                "Téléphone inscrit aux notifications",
            ),
            (
                "notification.device_removed",
                "Téléphone retiré des notifications",
            ),
        ],
    },
    ActionsModule {
        module: "module-reporting",
        categorie: CategorieAudit::JournalAudit,
        actions: &[
            ("report.exported", "Rapport exporté"),
            ("report.export_requested", "Export demandé"),
            ("report.export_downloaded", "Export téléchargé"),
            (
                "school.data_export_requested",
                "Copie des données de l'école demandée",
            ),
            (
                "support.data_export_requested",
                "Copie des données de l'école lancée par la plateforme",
            ),
            (
                "school.data_exported",
                "Copie des données de l'école préparée",
            ),
            (
                "school.data_export_downloaded",
                "Copie des données de l'école téléchargée",
            ),
        ],
    },
    ActionsModule {
        module: "module-platform",
        categorie: CategorieAudit::Plateforme,
        actions: &[
            ("subscription.plan_saved", "Plan d'abonnement enregistré"),
            ("subscription.created", "Abonnement créé"),
            ("subscription.changed", "Abonnement modifié"),
            ("subscription.suspended", "Abonnement suspendu"),
            ("subscription.reactivated", "Abonnement réactivé"),
            ("saas_invoice.issued", "Facture SaaS émise"),
            ("saas_invoice.paid", "Facture SaaS réglée"),
            ("support.access_granted", "Accès support accordé"),
            ("support.access_revoked", "Accès support révoqué"),
            ("saas_invoice.credited", "Avoir SaaS émis"),
            ("saas_rate.entered", "Taux de change de la plateforme saisi"),
            ("support.access_requested", "Accès support demandé"),
            ("support.access_refused", "Accès support refusé"),
            ("support.access_used", "Données consultées par le support"),
            (
                "saas_invoice.downloaded",
                "Facture ou reçu d'abonnement téléchargé",
            ),
            (
                "subscription_invoice.downloaded",
                "Facture ou reçu d'abonnement téléchargé par l'école",
            ),
            (
                "saas_expense.recorded",
                "Dépense de la plateforme enregistrée",
            ),
            ("saas_expense.reversed", "Dépense de la plateforme annulée"),
            ("saas_report.exported", "Résultat de la plateforme exporté"),
            (
                "saas_settings.updated",
                "Réglages de la plateforme modifiés",
            ),
            ("saas_message.sent", "Message envoyé par la plateforme"),
        ],
    },
    ActionsModule {
        module: "module-family",
        categorie: CategorieAudit::DonneesSensibles,
        actions: &[
            (
                "family.report_cards_read",
                "Bulletins consultés par la famille",
            ),
            (
                "family.finance_read",
                "Situation financière consultée par la famille",
            ),
        ],
    },
    ActionsModule {
        module: "module-sync",
        categorie: CategorieAudit::Presences,
        actions: &[(
            "sync.conflict_resolved",
            "Conflit de synchronisation résolu",
        )],
    },
];

/// `true` si l'action appartient à un module métier.
pub fn est_action_de_module(code: &str) -> bool {
    ACTIONS_MODULES
        .iter()
        .any(|module| module.actions.iter().any(|(action, _)| *action == code))
}
