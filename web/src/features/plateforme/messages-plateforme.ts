/**
 * Traduction locale des codes d'erreur stables du provisionnement d'un
 * établissement (US-05-01). Le message brut du serveur n'est jamais affiché.
 */
export function messageErreurProvisionnement(code: string): string {
  switch (code) {
    case "FORBIDDEN":
      return "Vous n'avez pas la permission de plateforme requise pour créer un établissement.";
    case "DOMAIN_ALREADY_USED":
      return "Ce domaine est déjà utilisé par un autre établissement. Choisissez un domaine distinct.";
    case "VALIDATION_ERROR":
      return "Les informations saisies sont invalides. Vérifiez le nom, le type, le pays, le domaine et l'adresse de l'administrateur initial.";
    case "SERVICE_UNAVAILABLE":
    case "INTERNAL_ERROR":
      return "Le service est momentanément indisponible. Réessayez dans un instant.";
    case "NETWORK_ERROR":
      return "La connexion au service a échoué. Vérifiez votre réseau puis réessayez.";
    default:
      return "L'action n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.";
  }
}

/** Renvoi de l'invitation du premier administrateur (US-05-01). */
export function messageErreurInvitation(code: string): string {
  switch (code) {
    case "OWNER_ALREADY_ACTIVE":
      return "Cet établissement a déjà un propriétaire : c'est à lui d'inviter ses utilisateurs.";
    case "TENANT_STATE_INVALID":
      return "Cet établissement est fermé : personne ne pourrait accepter l'invitation.";
    case "VALIDATION_ERROR":
      return "Cette adresse n'est pas valide.";
    case "FORBIDDEN":
      return "Vous n'avez pas la permission de plateforme requise pour inviter cet administrateur.";
    default:
      return messageErreurCycleVie(code);
  }
}

/** Libellé français d'un statut d'établissement (US-05-02). */
export function libelleStatutTenant(statut: string): string {
  switch (statut) {
    case "configuration":
      return "En configuration";
    case "pending":
      return "En attente";
    case "active":
      return "Actif";
    case "past_due":
      return "Impayé";
    case "suspended":
      return "Suspendu";
    case "archived":
      return "Archivé";
    default:
      return "Statut inconnu";
  }
}

/**
 * Traduction locale des codes d'erreur stables du cycle de vie d'un
 * établissement (US-05-02). Le message brut du serveur n'est jamais affiché.
 */
export function messageErreurCycleVie(code: string): string {
  switch (code) {
    case "FORBIDDEN":
      return "Vous n'avez pas la permission de plateforme requise pour gérer le cycle de vie de cet établissement.";
    case "TENANT_NOT_FOUND":
      return "Cet établissement est introuvable.";
    case "OWN_TENANT":
      return "Votre session passe par cet établissement : vous ne pouvez pas le fermer.";
    case "TENANT_STATE_INVALID":
      return "Cet établissement ne peut pas passer à cet état depuis son état actuel.";
    case "VALIDATION_ERROR":
      return "Le motif du changement d'état est invalide. Saisissez entre 5 et 500 caractères.";
    case "SERVICE_UNAVAILABLE":
    case "INTERNAL_ERROR":
      return "Le service est momentanément indisponible. Réessayez dans un instant.";
    case "NETWORK_ERROR":
      return "La connexion au service a échoué. Vérifiez votre réseau puis réessayez.";
    default:
      return "L'action n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.";
  }
}
