/**
 * Traduction locale des codes d'erreur stables du cycle de vie des
 * utilisateurs (US-03-05). Le message brut du serveur n'est jamais affiché.
 */
export function messageErreurUtilisateur(code: string): string {
  switch (code) {
    case "FORBIDDEN":
      return "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.";
    case "STEP_UP_REQUIRED":
      return "Votre identité n'a pas été confirmée : l'invitation n'est pas partie.";
    case "PRIVILEGE_ESCALATION":
      return "Vous ne pouvez donner que des droits que vous détenez, dans une portée au moins égale.";
    case "USER_NOT_FOUND":
      return "Cet utilisateur est introuvable dans cet établissement.";
    case "LAST_ACTIVE_ADMIN":
      return "Impossible de retirer l'accès au dernier administrateur actif de l'établissement.";
    case "USER_STATE_INVALID":
      return "Ce compte ne peut pas changer d'état dans sa situation actuelle.";
    case "VALIDATION_ERROR":
      return "Les informations saisies sont invalides. Vérifiez l'adresse e-mail et le rôle choisi.";
    case "SERVICE_UNAVAILABLE":
    case "INTERNAL_ERROR":
      return "Le service est momentanément indisponible. Réessayez dans un instant.";
    case "NETWORK_ERROR":
      return "La connexion au service a échoué. Vérifiez votre réseau puis réessayez.";
    default:
      return "L'action n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.";
  }
}

/** Renvoyer ou annuler une invitation (UX-IAM-02). */
export function messageErreurInvitation(
  code: string,
  details: string[] = [],
): string {
  switch (code) {
    case "INVITATION_NOT_FOUND":
      return "Cette invitation a déjà été acceptée, annulée ou remplacée. Rechargez la page.";
    case "VALIDATION_ERROR":
      return details.some((detail) => /^(role_code|scopes) /.test(detail))
        ? "Le rôle promis ne se donne plus ainsi dans votre établissement. Annulez cette invitation et faites-en une autre."
        : "Saisissez une adresse e-mail valide.";
    default:
      return messageErreurUtilisateur(code);
  }
}

/** Rouvrir l'accès d'un compte (FR-IAM-001). */
export function messageErreurReactivation(code: string): string {
  switch (code) {
    case "STEP_UP_REQUIRED":
      return "Votre identité n'a pas été confirmée : le compte reste fermé.";
    case "PRIVILEGE_ESCALATION":
      return "Vous ne pouvez rendre que des rôles dont vous détenez tous les droits. Décochez les autres.";
    case "EMPLOYEE_SUSPENDED":
      return "Cette personne est suspendue dans le personnel. Reprenez-la d'abord depuis sa fiche d'employé.";
    case "ACCOUNT_DISABLED":
      return "Ce compte a été bloqué par la plateforme. Contactez votre support.";
    case "USER_STATE_INVALID":
      return "Ce compte a déjà été rouvert. Rechargez la page.";
    case "VERSION_CONFLICT":
      return "Les rôles de cette personne viennent de changer. Rechargez la page.";
    case "ROLE_INACTIVE":
    case "ROLE_NOT_APPLICABLE":
      return "Un des rôles choisis ne se donne plus dans votre établissement. Décochez-le.";
    default:
      return messageErreurUtilisateur(code);
  }
}

/** Envoi d'un lien de réinitialisation à un membre (FR-IAM-011). */
export function messageErreurEnvoiLien(code: string): string {
  switch (code) {
    case "STEP_UP_REQUIRED":
      return "Votre identité n'a pas été confirmée : aucun lien n'est parti.";
    case "PRIVILEGE_ESCALATION":
      return "Ce membre a des droits que vous n'avez pas. Il peut choisir « Mot de passe oublié » sur l'écran de connexion.";
    case "PASSWORD_RESET_RECENT":
      return "Un envoi vient déjà d'être demandé pour cette personne. Réessayez dans deux minutes.";
    case "USER_STATE_INVALID":
      return "Ce compte n'a plus accès à l'établissement : un nouveau mot de passe ne le lui rendrait pas.";
    default:
      return messageErreurUtilisateur(code);
  }
}

/** Message français du nombre de sessions révoquées (`0`, `1`, `n`). */
export function messageSessionsRevoquees(nombre: number): string {
  if (nombre === 0) return "Aucune session active n'a été révoquée.";
  if (nombre === 1) return "1 session a été révoquée immédiatement.";
  return `${nombre} sessions ont été révoquées immédiatement.`;
}

/** Retirer un rôle demande de pouvoir l'accorder. */
export function messageErreurRetraitRole(code: string): string {
  return code === "PRIVILEGE_ESCALATION"
    ? "Vous ne pouvez retirer qu'un rôle dont vous détenez tous les droits, dans une portée au moins égale."
    : messageErreurAttributionRole(code);
}

/**
 * Traduction locale des codes d'erreur de l'attribution et du retrait des
 * rôles d'un membre (US-03-06, FR-IAM-003, FR-IAM-006, FR-IAM-007). Le
 * message brut du serveur n'est jamais affiché.
 */
export function messageErreurAttributionRole(code: string): string {
  switch (code) {
    case "FORBIDDEN":
      return "Vous n'avez pas la permission requise pour gérer les rôles de cet établissement.";
    case "PRIVILEGE_ESCALATION":
      return "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.";
    case "STEP_UP_REQUIRED":
      return "Votre identité n'a pas été confirmée : le rôle n'a pas été attribué.";
    case "USER_NOT_FOUND":
      return "Cet utilisateur est introuvable dans cet établissement.";
    case "ROLE_NOT_FOUND":
      return "Ce rôle est introuvable dans cet établissement.";
    case "ASSIGNMENT_NOT_FOUND":
      return "Cette attribution de rôle est introuvable ou a déjà été retirée.";
    case "USER_STATE_INVALID":
      return "Un rôle ne peut être attribué qu'à un membre actif de l'établissement.";
    case "ROLE_INACTIVE":
      return "Ce rôle personnalisé est désactivé et ne peut pas être attribué.";
    case "ROLE_NOT_APPLICABLE":
      return "Ce rôle ne se donne pas dans une école comme la vôtre : elle n'a pas de secondaire, ou n'est pas privée.";
    case "SCOPE_REQUIRED":
      return "Dites où vaut ce rôle.";
    case "VERSION_CONFLICT":
      return "Quelqu'un vient de changer ce rôle. Fermez cette fenêtre pour voir sa portée actuelle.";
    case "ROLE_ALREADY_ASSIGNED":
      return "Ce rôle est déjà attribué à ce membre.";
    case "VALIDATION_ERROR":
      return "La portée demandée ne correspond pas à ce rôle. Vérifiez le rôle et la portée choisis.";
    case "SERVICE_UNAVAILABLE":
    case "INTERNAL_ERROR":
      return "Le service est momentanément indisponible. Réessayez dans un instant.";
    case "NETWORK_ERROR":
      return "La connexion au service a échoué. Vérifiez votre réseau puis réessayez.";
    default:
      return "L'action n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.";
  }
}
