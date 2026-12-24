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
