/**
 * Traduction locale des codes d'erreur stables du journal d'audit (US-03-07,
 * FR-AUD-002, FR-AUD-004). Le message brut du serveur n'est jamais affiché.
 */
export function messageErreurAudit(code: string): string {
  switch (code) {
    case "FORBIDDEN":
      return "Vous n'avez pas la permission requise pour consulter ou exporter le journal d'audit de cet établissement.";
    case "EXPORT_TOO_LARGE":
      return "L'export est limité à 5 000 entrées ; affinez les filtres avant de réessayer.";
    case "VALIDATION_ERROR":
      return "Les filtres du journal d'audit sont invalides. Vérifiez l'action et les dates choisies.";
    case "SERVICE_UNAVAILABLE":
    case "INTERNAL_ERROR":
      return "Le service est momentanément indisponible. Réessayez dans un instant.";
    case "NETWORK_ERROR":
      return "La connexion au service a échoué. Vérifiez votre réseau puis réessayez.";
    default:
      return "L'action n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.";
  }
}

/** Ce qui vient d'être exporté ; un classeur ne dit pas son nombre d'entrées. */
export function messageExportAudit(entrees: number | null): string {
  if (entrees === null) return "Classeur Excel généré.";
  if (entrees === 0) return "Export CSV généré (aucune entrée).";
  if (entrees === 1) return "Export CSV généré (1 entrée).";
  return `Export CSV généré (${entrees} entrées).`;
}
