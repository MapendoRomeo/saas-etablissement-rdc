"use client";

import { ReferenceSupport } from "@/components/patterns/alerte";
import { EtatPage } from "@/components/shell/etat-page";
import { Button } from "@/components/ui/button";
import type { ErreurApi } from "@/lib/api/requetes";
import { naviguerVers } from "@/lib/navigation";

/** Session illisible : établissement suspendu, accès retiré ou panne. */
export function ErreurSession({
  erreur,
  surNouvelEssai,
}: {
  erreur: ErreurApi;
  surNouvelEssai: () => void;
}) {
  const refus = erreur.statut === 403;
  return (
    <EtatPage
      titre={
        refus
          ? "Cet établissement n'est pas accessible"
          : "Votre espace n'a pas pu être ouvert"
      }
      actions={
        <>
          {refus ? null : (
            <Button onClick={surNouvelEssai}>Réessayer</Button>
          )}
          <Button
            variant={refus ? "primary" : "secondary"}
            onClick={() => naviguerVers("/connexion/etablissement")}
          >
            Changer d&apos;établissement
          </Button>
        </>
      }
    >
      <p>{erreur.message}</p>
      {erreur.requestId ? (
        <ReferenceSupport requestId={erreur.requestId} />
      ) : null}
    </EtatPage>
  );
}
