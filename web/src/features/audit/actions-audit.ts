/**
 * Libellés français des actions du journal d'audit (US-03-07, US-18-03,
 * UX-IAM-07). Chaque code est la source de vérité côté API ; un code inconnu
 * (actions futures) est affiché tel quel plutôt que masqué.
 */

import type { ResultatAudit } from "@/lib/api/audit";

export type ActionAudit = { code: string; libelle: string };

/** Résultats dérivés du code d'action côté API (filtre et détail). */
export const RESULTATS_AUDIT: Array<{
  code: ResultatAudit;
  libelle: string;
}> = [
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

/** Types de ressource filtrables dans le journal (liste de l'API). */
export const TYPES_RESSOURCE_AUDIT: ActionAudit[] = [
  { code: "user", libelle: "Utilisateur" },
  { code: "tenant_membership", libelle: "Appartenance à l'établissement" },
  { code: "tenant_invitation", libelle: "Invitation" },
  { code: "custom_role", libelle: "Rôle personnalisé" },
  { code: "tenant", libelle: "Établissement" },
  { code: "audit_journal", libelle: "Journal d'audit" },
];

export const ACTIONS_AUDIT: ActionAudit[] = [
  { code: "iam.role_assigned", libelle: "Attribution de rôle" },
  { code: "iam.role_removed", libelle: "Retrait de rôle" },
  { code: "iam.privilege_escalation_refused", libelle: "Escalade de privilèges refusée" },
  { code: "iam.role_created", libelle: "Rôle personnalisé créé" },
  { code: "iam.role_updated", libelle: "Rôle personnalisé modifié" },
  { code: "iam.role_scope_updated", libelle: "Portée de rôle modifiée" },
  { code: "iam.role_activated", libelle: "Rôle personnalisé réactivé" },
  { code: "iam.role_deactivated", libelle: "Rôle personnalisé désactivé" },
  { code: "iam.role_deleted", libelle: "Rôle personnalisé supprimé" },
  { code: "iam.user_deactivated", libelle: "Utilisateur désactivé" },
  { code: "iam.user_archived", libelle: "Utilisateur archivé" },
  { code: "iam.user_sessions_revoked", libelle: "Sessions d'un membre révoquées" },
  { code: "iam.invitation_created", libelle: "Invitation créée" },
  { code: "iam.invitation_accepted", libelle: "Invitation acceptée" },
  { code: "iam.login_succeeded", libelle: "Connexion réussie" },
  { code: "iam.login_failed", libelle: "Connexion refusée" },
  { code: "iam.session_created", libelle: "Session ouverte" },
  { code: "iam.session_revoked", libelle: "Session fermée" },
  { code: "iam.tenant_switch_refused", libelle: "Changement d'établissement refusé" },
  { code: "iam.email_verification_sent", libelle: "Vérification d'e-mail envoyée" },
  { code: "iam.email_verified", libelle: "E-mail vérifié" },
  { code: "iam.password_reset_requested", libelle: "Réinitialisation de mot de passe demandée" },
  { code: "iam.password_reset_completed", libelle: "Réinitialisation de mot de passe effectuée" },
  { code: "iam.mfa_enrollment_started", libelle: "Enrôlement MFA démarré" },
  { code: "iam.mfa_enabled", libelle: "MFA activée" },
  { code: "iam.mfa_verified", libelle: "Vérification MFA réussie" },
  { code: "iam.mfa_failed", libelle: "Vérification MFA refusée" },
  { code: "iam.step_up_granted", libelle: "Réauthentification accordée" },
  { code: "iam.step_up_failed", libelle: "Réauthentification refusée" },
  { code: "audit.exported", libelle: "Export du journal d'audit" },
  { code: "tenant.education_levels_updated", libelle: "Niveaux d'enseignement mis à jour" },
];

const LIBELLES: ReadonlyMap<string, string> = new Map(
  ACTIONS_AUDIT.map((action) => [action.code, action.libelle]),
);

/** Libellé français d'un code d'action ; le code brut si inconnu. */
export function libelleActionAudit(code: string): string {
  return LIBELLES.get(code) ?? code;
}
