/**
 * Libellés français du journal d'audit (US-03-07, US-18-02, US-18-03).
 *
 * Les codes viennent de l'API : `audit_matrice.rs` (socle) et
 * `audit_modules.rs` (modules métier). `tests/unit/actions-audit.test.ts` lit
 * ces deux registres et échoue si une action n'a pas de libellé ici, ou si un
 * libellé ne correspond plus à rien. Un code inconnu s'affiche tel quel, il
 * n'est jamais masqué.
 */

import type { ResultatAudit } from "@/lib/api/audit";

export type ActionAudit = { code: string; libelle: string };

export type DomaineAudit = {
  cle: string;
  libelle: string;
  actions: readonly ActionAudit[];
};

function actions(
  ...paires: readonly (readonly [code: string, libelle: string])[]
): ActionAudit[] {
  return paires.map(([code, libelle]) => ({ code, libelle }));
}

/** Actions regroupées comme les menus de l'application. */
export const DOMAINES_AUDIT: readonly DomaineAudit[] = [
  {
    cle: "connexion",
    libelle: "Connexion et sécurité",
    actions: actions(
      ["iam.login_succeeded", "Connexion réussie"],
      ["iam.login_failed", "Connexion refusée"],
      ["iam.session_created", "Session ouverte"],
      ["iam.session_revoked", "Session fermée"],
      ["iam.user_sessions_revoked", "Sessions d'un membre révoquées"],
      ["iam.tenant_switch_refused", "Changement d'établissement refusé"],
      ["iam.email_verification_sent", "Vérification d'e-mail envoyée"],
      ["iam.email_verified", "E-mail vérifié"],
      [
        "iam.password_reset_requested",
        "Réinitialisation de mot de passe demandée",
      ],
      [
        "iam.password_reset_completed",
        "Réinitialisation de mot de passe effectuée",
      ],
      ["iam.password_changed", "Mot de passe changé"],
      ["iam.mfa_enrollment_started", "Enrôlement MFA démarré"],
      ["iam.mfa_enabled", "MFA activée"],
      ["iam.mfa_verified", "Vérification MFA réussie"],
      ["iam.mfa_failed", "Vérification MFA refusée"],
      ["iam.mfa_replaced", "Second facteur remplacé"],
      [
        "iam.mfa_replacement_authorized",
        "Remplacement du second facteur autorisé par la plateforme",
      ],
      ["iam.mfa_recovery_codes_renewed", "Codes de secours renouvelés"],
      ["iam.step_up_granted", "Réauthentification accordée"],
      ["iam.step_up_failed", "Réauthentification refusée"],
    ),
  },
  {
    cle: "utilisateurs",
    libelle: "Utilisateurs et rôles",
    actions: actions(
      ["iam.invitation_created", "Invitation créée"],
      ["iam.invitation_accepted", "Invitation acceptée"],
      ["iam.invitation_revoked", "Invitation annulée ou remplacée"],
      ["iam.user_deactivated", "Utilisateur désactivé"],
      ["iam.user_archived", "Utilisateur archivé"],
      ["iam.user_reactivated", "Utilisateur réactivé"],
      ["iam.role_assigned", "Attribution de rôle"],
      ["iam.role_removed", "Retrait de rôle"],
      ["iam.assignment_scope_updated", "Portée d'un rôle changée"],
      ["iam.privilege_escalation_refused", "Escalade de privilèges refusée"],
      ["iam.role_created", "Rôle personnalisé créé"],
      ["iam.role_updated", "Rôle personnalisé modifié"],
      ["iam.role_scope_updated", "Portée de rôle modifiée"],
      ["iam.role_activated", "Rôle personnalisé réactivé"],
      ["iam.role_deactivated", "Rôle personnalisé désactivé"],
      ["iam.role_deleted", "Rôle personnalisé supprimé"],
    ),
  },
  {
    cle: "etablissement",
    libelle: "Établissement et années",
    actions: actions(
      ["school.updated", "Identité de l'école modifiée"],
      ["school.logo_updated", "Logo de l'école modifié"],
      ["school.signature_updated", "Signature de l'école modifiée"],
      ["campus.created", "Campus créé"],
      ["campus.updated", "Campus modifié"],
      ["tenant.education_levels_updated", "Niveaux d'enseignement mis à jour"],
      ["tenant.ownership_updated", "Statut de l'école modifié"],
      ["academic_year.created", "Année scolaire créée"],
      ["academic_year.updated", "Année scolaire modifiée"],
      ["academic_year.activated", "Année scolaire activée"],
      ["academic_year.closed", "Année scolaire clôturée"],
      ["academic_year.reopened", "Année scolaire rouverte"],
      ["period.created", "Période créée"],
      ["period.updated", "Période modifiée"],
      ["period.deleted", "Période supprimée"],
      ["period.status_changed", "Statut de période changé"],
      ["numbering.updated", "Numérotation modifiée"],
      ["iam.platform_access_granted", "Accès à la plateforme donné"],
      ["iam.platform_access_revoked", "Accès à la plateforme retiré"],
      ["tenant.provisioned", "Établissement créé par la plateforme"],
      ["tenant.activated", "Établissement activé"],
      ["tenant.suspended", "Établissement suspendu"],
      ["tenant.reactivated", "Établissement réactivé"],
      ["tenant.archived", "Établissement archivé"],
      ["tenant.application_accepted", "Demande d'inscription d'école acceptée"],
      ["tenant.application_refused", "Demande d'inscription d'école refusée"],
      [
        "tenant.application_held",
        "Demande d'inscription d'école mise en attente",
      ],
    ),
  },
  {
    cle: "structure",
    libelle: "Classes et matières",
    actions: actions(
      [
        "academic.structure_initialized",
        "Structure pédagogique initialisée",
      ],
      ["academic.cycle_saved", "Cycle enregistré"],
      ["academic.grade_saved", "Grade enregistré"],
      ["academic.section_saved", "Section enregistrée"],
      ["academic.class_created", "Classe créée"],
      ["academic.class_updated", "Classe modifiée"],
      ["academic.class_archived", "Classe archivée"],
      ["academic.class_settings_saved", "Règles des classes enregistrées"],
      ["academic.subject_saved", "Matière enregistrée"],
      ["academic.offering_saved", "Offre de matière enregistrée"],
      ["academic.offering_removed", "Offre de matière retirée"],
      ["academic.class_subject_saved", "Cours de classe enregistré"],
      ["academic.class_subject_deactivated", "Cours de classe désactivé"],
    ),
  },
  {
    cle: "eleves",
    libelle: "Élèves et familles",
    actions: actions(
      ["student.created", "Élève créé"],
      ["student.updated", "Élève modifié"],
      ["student.archived", "Élève archivé"],
      ["student.restored", "Élève restauré"],
      ["student.photo_updated", "Photo d'un élève modifiée"],
      ["student.duplicate_dismissed", "Doublon possible écarté"],
      ["student.duplicate_restored", "Doublon possible remis à vérifier"],
      ["student.removed", "Élève retiré, son import est annulé"],
      ["student_import.deposited", "Fichier d'élèves déposé"],
      ["student_import.abandoned", "Fichier d'élèves abandonné"],
      ["student_import.confirmed", "Élèves importés"],
      ["student_import.cancelled", "Import d'élèves annulé"],
      ["student.medical_read", "Dossier médical consulté"],
      ["student.medical_updated", "Dossier médical modifié"],
      ["guardian.created", "Tuteur créé"],
      ["guardian.updated", "Tuteur modifié"],
      ["guardian.linked", "Tuteur lié à un élève"],
      ["guardian.unlinked", "Lien tuteur-élève terminé"],
      ["guardian.verified", "Lien tuteur-élève vérifié"],
      ["person.account_linked", "Personne rattachée à un compte"],
      ["student_category.saved", "Catégorie d'élèves enregistrée"],
      ["enrollment.created", "Inscription créée"],
      ["enrollment.draft_created", "Préinscription créée"],
      ["enrollment.confirmed", "Préinscription confirmée"],
      ["enrollment.abandoned", "Préinscription abandonnée"],
      ["enrollment.class_changed", "Changement de classe"],
      ["enrollment.transferred", "Élève transféré"],
      ["enrollment.withdrawn", "Inscription retirée"],
      ["enrollment.completed", "Inscription terminée"],
      ["family.report_cards_read", "Bulletins consultés par la famille"],
      [
        "family.finance_read",
        "Situation financière consultée par la famille",
      ],
    ),
  },
  {
    cle: "personnel",
    libelle: "Personnel et contrats",
    actions: actions(
      ["employee.created", "Employé créé"],
      ["employee.updated", "Employé modifié"],
      ["employee.status_changed", "Statut d'employé changé"],
      ["employee.archived", "Employé archivé"],
      ["teacher.saved", "Profil enseignant enregistré"],
      ["contract_type.saved", "Type de contrat enregistré"],
      ["contract.created", "Contrat créé"],
      ["contract.updated", "Contrat modifié"],
      ["contract.activated", "Contrat activé"],
      ["contract.ended", "Contrat terminé"],
      ["salary.revised", "Salaire révisé"],
      ["assignment.homeroom_set", "Titulaire désigné"],
      ["assignment.homeroom_ended", "Titulariat terminé"],
      ["assignment.course_set", "Cours affecté"],
      ["assignment.course_ended", "Affectation terminée"],
      ["assignment.replaced", "Remplaçant désigné"],
      ["assignment.replacement_stopped", "Remplacement arrêté"],
      ["person.contact_updated", "Coordonnées modifiées"],
    ),
  },
  {
    cle: "emploi-du-temps",
    libelle: "Emploi du temps",
    actions: actions(
      ["room.saved", "Salle enregistrée"],
      ["time_slot.saved", "Créneau enregistré"],
      ["time_slot.deleted", "Créneau supprimé"],
      ["timetable.entry_saved", "Cours planifié"],
      ["timetable.entry_deleted", "Cours retiré de l'emploi du temps"],
      ["timetable.published", "Emploi du temps publié"],
      ["timetable.settings_saved", "Règle des heures prévues enregistrée"],
    ),
  },
  {
    cle: "presences",
    libelle: "Présences",
    actions: actions(
      ["attendance.session_opened", "Appel ouvert"],
      ["attendance.recorded", "Présences saisies"],
      ["attendance.submitted", "Appel validé"],
      ["attendance.corrected", "Présence corrigée"],
      ["attendance.conflict_detected", "Deux saisies différentes à l'appel"],
      ["attendance.conflict_resolved", "Conflit d'appel tranché"],
      ["attendance.locked", "Feuille d'appel verrouillée"],
      ["attendance.justification_submitted", "Justificatif déposé"],
      ["attendance.justification_reviewed", "Justificatif traité"],
      ["sync.conflict_resolved", "Conflit de synchronisation résolu"],
    ),
  },
  {
    cle: "notes",
    libelle: "Notes et bulletins",
    actions: actions(
      ["grading.category_saved", "Catégorie d'évaluation enregistrée"],
      ["grading.scheme_saved", "Barème enregistré"],
      ["grading.appreciation_saved", "Appréciations enregistrées"],
      ["grading.decision_rule_saved", "Règle de décision enregistrée"],
      ["evaluation.created", "Évaluation créée"],
      ["evaluation.updated", "Évaluation modifiée"],
      ["evaluation.deleted", "Évaluation supprimée"],
      ["evaluation.published", "Notes publiées"],
      ["evaluation.hidden", "Notes masquées aux familles"],
      ["evaluation.shown", "Notes montrées de nouveau aux familles"],
      ["evaluation.reminded", "Enseignant relancé pour des notes manquantes"],
      ["mark.recorded", "Notes saisies"],
      ["mark.corrected", "Note corrigée"],
      ["result.computed", "Résultats calculés"],
      ["reportcard.template_saved", "Modèle de bulletin enregistré"],
      ["reportcard.generated", "Bulletins générés"],
      ["reportcard.reviewed", "Bulletin contrôlé"],
      ["reportcard.appraised", "Conduite et application saisies"],
      ["reportcard.published", "Bulletins publiés"],
      ["reportcard.amended", "Bulletin corrigé par avenant"],
      ["reportcard.viewed", "Bulletin consulté à l'écran"],
      ["reportcard.downloaded", "Bulletin téléchargé"],
    ),
  },
  {
    cle: "facturation",
    libelle: "Frais et factures",
    actions: actions(
      ["fee.created", "Frais créé"],
      ["fee.updated", "Frais modifié"],
      ["fee.archived", "Frais archivé"],
      ["discount.requested", "Remise demandée"],
      ["discount.approved", "Remise approuvée"],
      ["discount.rejected", "Remise refusée"],
      ["invoice.created", "Facture créée"],
      ["invoice.issued", "Facture émise"],
      ["invoice.voided", "Facture annulée"],
      ["invoice.downloaded", "Facture téléchargée"],
      ["credit_note.issued", "Avoir émis"],
      ["credit_note.downloaded", "Avoir téléchargé"],
      ["payment_plan.granted", "Échéancier accordé"],
      ["payment_plan.removed", "Échéancier retiré"],
      ["invoice.reminded", "Facture relancée"],
      ["balances.exported", "Impayés exportés"],
      ["finance_settings.saved", "Règles financières enregistrées"],
      ["exchange_rate.entered", "Taux de change saisi"],
      ["exchange_rate.validated", "Taux de change validé"],
    ),
  },
  {
    cle: "caisse",
    libelle: "Paiements et dépenses",
    actions: actions(
      ["payment_method.saved", "Mode de paiement enregistré"],
      ["cash_register.saved", "Caisse enregistrée"],
      ["cash_session.opened", "Caisse ouverte"],
      ["cash_session.closed", "Caisse clôturée"],
      ["payment.recorded", "Paiement encaissé"],
      ["payment.reversed", "Paiement annulé"],
      ["credit.allocated", "Crédit affecté à des factures"],
      ["receipt.downloaded", "Reçu téléchargé"],
      ["refund.requested", "Remboursement demandé"],
      ["refund.approved", "Remboursement approuvé"],
      ["refund.rejected", "Remboursement refusé"],
      ["refund.paid", "Remboursement versé"],
      ["expense_category.saved", "Catégorie de dépense enregistrée"],
      ["expense.created", "Dépense créée"],
      ["expense.updated", "Dépense modifiée"],
      ["expense.submitted", "Dépense soumise"],
      ["expense.first_approved", "Premier accord sur une dépense"],
      ["expense.approved", "Dépense approuvée"],
      ["expense.rejected", "Dépense refusée"],
      ["expense.paid", "Dépense payée"],
      ["expense.reversed", "Dépense contre-passée"],
    ),
  },
  {
    cle: "paie",
    libelle: "Paie",
    actions: actions(
      ["payroll.component_saved", "Rubrique de paie enregistrée"],
      ["payroll.contract_component_saved", "Rubrique de contrat enregistrée"],
      ["payroll.advance_requested", "Avance demandée"],
      ["payroll.advance_approved", "Avance approuvée"],
      ["payroll.advance_cancelled", "Avance annulée"],
      ["payroll.advance_repaid", "Avance remboursée"],
      ["payroll.variable_saved", "Absence ou heures enregistrées"],
      ["payroll.variable_deleted", "Absence ou heures retirées"],
      ["payroll.run_created", "Cycle de paie créé"],
      ["payroll.run_calculated", "Paie calculée"],
      ["payroll.run_approved", "Paie approuvée"],
      ["payroll.run_paid", "Paie versée"],
      ["payroll.run_closed", "Paie clôturée"],
      ["payroll.run_cancelled", "Cycle de paie annulé"],
      ["payroll.payslip_paid", "Salaire versé"],
      ["payroll.payslip_payment_failed", "Virement de salaire non abouti"],
      ["payslip.downloaded", "Fiche de paie téléchargée"],
    ),
  },
  {
    cle: "documents",
    libelle: "Documents et annonces",
    actions: actions(
      ["document.upload_requested", "Téléversement demandé"],
      ["document.uploaded", "Document reçu"],
      ["document.scanned", "Document analysé"],
      ["document.downloaded", "Document téléchargé"],
      ["document.deleted", "Document supprimé"],
      ["document.purged", "Fichier supprimé effacé du stockage"],
      ["notification.sent", "Annonce envoyée"],
      [
        "notification.preferences_updated",
        "Préférences de notification modifiées",
      ],
      [
        "notification.device_registered",
        "Téléphone inscrit aux notifications",
      ],
      ["notification.device_removed", "Téléphone retiré des notifications"],
    ),
  },
  {
    cle: "exports",
    libelle: "Rapports et exports",
    actions: actions(
      ["report.exported", "Rapport exporté"],
      ["report.export_requested", "Export demandé"],
      ["report.export_downloaded", "Export téléchargé"],
      ["school.data_export_requested", "Copie des données de l'école demandée"],
      [
        "support.data_export_requested",
        "Copie des données de l'école lancée par la plateforme",
      ],
      ["school.data_exported", "Copie des données de l'école préparée"],
      [
        "school.data_export_downloaded",
        "Copie des données de l'école téléchargée",
      ],
      ["audit.exported", "Export du journal d'audit"],
    ),
  },
  {
    cle: "abonnement",
    libelle: "Abonnement et support",
    actions: actions(
      ["subscription.plan_saved", "Plan d'abonnement enregistré"],
      ["subscription.created", "Abonnement créé"],
      ["subscription.changed", "Abonnement modifié"],
      ["subscription.suspended", "Abonnement suspendu"],
      ["subscription.reactivated", "Abonnement réactivé"],
      ["saas_invoice.issued", "Facture SaaS émise"],
      ["saas_invoice.paid", "Facture SaaS réglée"],
      ["saas_invoice.credited", "Avoir SaaS émis"],
      ["saas_rate.entered", "Taux de change de la plateforme saisi"],
      ["support.access_requested", "Accès support demandé"],
      ["support.access_granted", "Accès support accordé"],
      ["support.access_refused", "Accès support refusé"],
      ["support.access_revoked", "Accès support révoqué"],
      ["support.access_used", "Données consultées par le support"],
      [
        "saas_invoice.downloaded",
        "Facture ou reçu d'abonnement téléchargé",
      ],
      [
        "subscription_invoice.downloaded",
        "Facture ou reçu d'abonnement téléchargé par l'école",
      ],
      ["saas_expense.recorded", "Dépense de la plateforme enregistrée"],
      ["saas_expense.reversed", "Dépense de la plateforme annulée"],
      ["saas_report.exported", "Résultat de la plateforme exporté"],
      ["saas_settings.updated", "Réglages de la plateforme modifiés"],
      ["saas_message.sent", "Message envoyé par la plateforme"],
    ),
  },
];

export const ACTIONS_AUDIT: readonly ActionAudit[] = DOMAINES_AUDIT.flatMap(
  (domaine) => domaine.actions,
);

const LIBELLES: ReadonlyMap<string, string> = new Map(
  ACTIONS_AUDIT.map((action) => [action.code, action.libelle]),
);

/** Libellé français d'un code d'action ; le code brut si inconnu. */
export function libelleActionAudit(code: string): string {
  return LIBELLES.get(code) ?? code;
}

/** Domaine d'une action, pour la situer ; `undefined` si elle est inconnue. */
export function domaineActionAudit(code: string): DomaineAudit | undefined {
  return DOMAINES_AUDIT.find((domaine) =>
    domaine.actions.some((action) => action.code === code),
  );
}

/** Résultats dérivés du code d'action côté API (filtre et détail). */
export const RESULTATS_AUDIT: readonly {
  code: ResultatAudit;
  libelle: string;
}[] = [
  { code: "success", libelle: "Succès" },
  { code: "failure", libelle: "Échec" },
  { code: "refused", libelle: "Refus" },
];

const LIBELLES_RESULTATS: ReadonlyMap<string, string> = new Map(
  RESULTATS_AUDIT.map((resultat) => [resultat.code, resultat.libelle]),
);

/** Libellé français d'un code de résultat ; le code brut si inconnu. */
export function libelleResultatAudit(code: string): string {
  return LIBELLES_RESULTATS.get(code) ?? code;
}

/** Objets visés par une action, dans l'ordre alphabétique des libellés. */
export const TYPES_RESSOURCE_AUDIT: readonly ActionAudit[] = actions(
  ["support_access", "Accès support"],
  ["teaching_assignment", "Affectation de cours"],
  ["academic_year", "Année scolaire"],
  ["announcement", "Annonce"],
  ["tenant_membership", "Appartenance à l'établissement"],
  ["attendance_session", "Appel"],
  ["employee_advance", "Avance sur salaire"],
  ["assessment_scheme", "Barème"],
  ["report_card", "Bulletin"],
  ["cash_register", "Caisse"],
  ["campus", "Campus"],
  ["student_category", "Catégorie d'élèves"],
  ["evaluation_category", "Catégorie d'évaluation"],
  ["expense_category", "Catégorie de dépense"],
  ["class", "Classe"],
  ["class_settings", "Règles des classes"],
  ["timetable_settings", "Règles de l'emploi du temps"],
  ["contract", "Contrat"],
  ["class_subject", "Cours d'une classe"],
  ["timetable_entry", "Cours planifié"],
  ["time_slot", "Créneau horaire"],
  ["cycle", "Cycle"],
  ["payroll_run", "Cycle de paie"],
  ["school_application", "Demande d'inscription d'école"],
  ["expense", "Dépense"],
  ["document", "Document"],
  ["student", "Élève"],
  ["student_import", "Import d'élèves"],
  ["timetable", "Emploi du temps"],
  ["employee", "Employé"],
  ["teacher", "Enseignant"],
  ["tenant", "Établissement"],
  ["evaluation", "Évaluation"],
  ["payment_plan", "Échéancier"],
  ["finance_settings", "Règles financières"],
  ["invoice", "Facture"],
  ["saas_invoice", "Facture SaaS"],
  ["payslip", "Fiche de paie"],
  ["fee", "Frais"],
  ["grade", "Grade"],
  ["appreciation_scale", "Grille d'appréciations"],
  ["school", "Identité de l'école"],
  ["enrollment", "Inscription"],
  ["tenant_invitation", "Invitation"],
  ["audit_journal", "Journal d'audit"],
  ["absence_justification", "Justificatif d'absence"],
  ["guardian_student", "Lien tuteur-élève"],
  ["subject", "Matière"],
  ["report_card_template", "Modèle de bulletin"],
  ["payment_method", "Mode de paiement"],
  ["mark", "Note"],
  ["numbering_rule", "Numérotation"],
  ["payment", "Paiement"],
  ["academic_period", "Période"],
  ["person", "Personne"],
  ["saas_plan", "Plan d'abonnement"],
  ["saas_subscription", "Abonnement"],
  ["notification_preferences", "Préférences de notification"],
  ["report", "Rapport"],
  ["receipt", "Reçu"],
  ["decision_rule", "Règle de décision"],
  ["refund", "Remboursement"],
  ["discount", "Remise"],
  ["salary_revision", "Révision de salaire"],
  ["custom_role", "Rôle personnalisé"],
  ["salary_component", "Rubrique de paie"],
  ["room", "Salle"],
  ["section", "Section"],
  ["cash_session", "Session de caisse"],
  ["exchange_rate", "Taux de change"],
  ["device_token", "Téléphone"],
  ["saas_exchange_rate", "Taux de change de la plateforme"],
  ["saas_expense", "Dépense de la plateforme"],
  ["saas_report", "Résultat de la plateforme"],
  ["saas_settings", "Réglages de la plateforme"],
  ["saas_message", "Message de la plateforme"],
  ["homeroom_assignment", "Titulariat"],
  ["guardian", "Tuteur"],
  ["contract_type", "Type de contrat"],
  ["user", "Utilisateur"],
).sort((a, b) => a.libelle.localeCompare(b.libelle, "fr"));

const LIBELLES_RESSOURCES: ReadonlyMap<string, string> = new Map(
  TYPES_RESSOURCE_AUDIT.map((type) => [type.code, type.libelle]),
);

/** Libellé français d'un type de ressource ; le code brut si inconnu. */
export function libelleRessourceAudit(code: string): string {
  return LIBELLES_RESSOURCES.get(code) ?? code;
}
