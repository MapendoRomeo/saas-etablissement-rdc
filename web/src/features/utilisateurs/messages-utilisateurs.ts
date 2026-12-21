/**
 * Traduction locale des codes d'erreur stables du cycle de vie des
 * utilisateurs (US-03-05). Le message brut du serveur n'est jamais affiché.
 */
export function messageErreurUtilisateur(code: string): string {
  switch (code) {
    case "FORBIDDEN":
      return "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.";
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
