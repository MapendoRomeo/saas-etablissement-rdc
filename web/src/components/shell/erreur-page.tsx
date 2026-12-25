"use client";

import * as React from "react";
import { ReferenceSupport } from "@/components/patterns/alerte";
import { EtatPage } from "@/components/shell/etat-page";
import { Button } from "@/components/ui/button";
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

/** Page 500 : une erreur de rendu ne laisse jamais un écran blanc. */
export function ErreurPage({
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
    <EtatPage
      titre="Cette page a rencontré un problème"
      actions={
        <>
          <Button onClick={surNouvelEssai}>Réessayer</Button>
          <Button variant="secondary" onClick={() => naviguerVers("/espace")}>
            Retour à l&apos;accueil
          </Button>
        </>
      }
    >
      <p>
        Vos données enregistrées ne sont pas touchées. Réessayez ; si le
        problème persiste, contactez votre support.
      </p>
      {reference ? <ReferenceSupport requestId={reference} /> : null}
    </EtatPage>
  );
}
