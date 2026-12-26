"use client";

import * as React from "react";
import { ReferenceSupport } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { EnteteEtape } from "@/features/auth/cadre";
import { naviguerVers } from "@/lib/navigation";

/** `digest` relie l'erreur affichée au journal du serveur. */
function referenceDe(erreur: unknown): string | undefined {
  if (typeof erreur !== "object" || erreur === null) return undefined;
  const { digest, requestId } = erreur as {
    digest?: unknown;
    requestId?: unknown;
  };
  if (typeof requestId === "string") return requestId;
  return typeof digest === "string" ? digest : undefined;
}

/** Erreur de rendu : une phrase, un nouvel essai, une sortie. */
export function EtatErreur({
  erreur,
  surNouvelEssai,
}: {
  erreur: unknown;
  surNouvelEssai: () => void;
}) {
  React.useEffect(() => {
    console.error(erreur);
  }, [erreur]);
  const reference = referenceDe(erreur);
  return (
    <div className="flex flex-col gap-8">
      <EnteteEtape titre="Cette page a rencontré un problème">
        Vos données enregistrées ne sont pas touchées. Réessayez&nbsp;; si le
        problème persiste, contactez votre support.
      </EnteteEtape>
      {reference ? <ReferenceSupport requestId={reference} /> : null}
      <div className="flex flex-wrap gap-3">
        <Button size="lg" onClick={surNouvelEssai}>
          Réessayer
        </Button>
        <Button
          size="lg"
          variant="secondary"
          onClick={() => naviguerVers("/espace")}
        >
          Retour à l&apos;accueil
        </Button>
      </div>
    </div>
  );
}
