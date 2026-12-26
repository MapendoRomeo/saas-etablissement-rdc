"use client";

import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import type { EchecApi } from "@/lib/api/client";

export type Echec = { limite: boolean; requestId?: string };

export const echecDe = ({ statut, requestId }: EchecApi): Echec => ({
  limite: statut === 429,
  requestId,
});

/** Envoi sans suite : la saisie est gardée, et l'on sait quoi faire. */
export function EchecEnvoi({
  echec,
  surReprise,
}: {
  echec: Echec | null;
  surReprise: () => void;
}) {
  if (!echec) return null;
  return echec.limite ? (
    <Alerte
      ton="danger"
      titre="Trop de demandes sont parties de cette connexion."
    >
      Réessayez dans une heure au plus. Votre saisie reste ici tant que cette page
      est ouverte.
    </Alerte>
  ) : (
    <ErrorState
      title="L'envoi n'a pas abouti."
      description="Votre saisie est gardée. Vérifiez votre connexion, puis réessayez."
      requestId={echec.requestId}
      onRetry={surReprise}
    />
  );
}
