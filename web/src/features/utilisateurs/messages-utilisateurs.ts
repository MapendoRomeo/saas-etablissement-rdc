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
      return "Ce rôle est réservé au secondaire, or l'établissement n'a pas de niveau secondaire activé.";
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
