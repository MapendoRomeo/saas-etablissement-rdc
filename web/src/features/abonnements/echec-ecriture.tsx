import { AlerteErreur } from "@/components/patterns/alerte";
import type { ErreurApi } from "@/lib/api/requetes";

/** Échec d'une action faite hors formulaire : le message et sa référence. */
export function EchecEcriture({ erreur }: { erreur: ErreurApi | null }) {
  if (!erreur) return null;
  return (
    <AlerteErreur
      titre={erreur.message}
      details={erreur.details}
      requestId={erreur.requestId}
    />
  );
}
