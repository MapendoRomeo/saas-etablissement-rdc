"use client";

import * as React from "react";
import { Download } from "lucide-react";
import { ReferenceSupport } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import type { ResultatApi } from "@/lib/api/client";

export type BoutonFichierProps = {
  libelle: string;
  /** Nom complet pour les lecteurs d'écran, ex. « Ouvrir le bulletin Période 1 ». */
  description: string;
  ouvrir: () => Promise<ResultatApi<unknown>>;
  surOuverture?: () => void;
  /** Le geste principal de l'écran, un seul ; neutre sinon. */
  principal?: boolean;
};

/**
 * Télécharge un document. Sur une connexion lente l'attente se voit dans le
 * bouton, et un échec s'explique ici plutôt que dans un onglet vide.
 */
export function BoutonFichier({
  libelle,
  description,
  ouvrir,
  surOuverture,
  principal = false,
}: BoutonFichierProps) {
  const [enCours, setEnCours] = React.useState(false);
  const [echec, setEchec] = React.useState<{
    message: string;
    requestId?: string;
  } | null>(null);

  async function lancer() {
    setEnCours(true);
    setEchec(null);
    const resultat = await ouvrir();
    setEnCours(false);
    if (resultat.ok) surOuverture?.();
    else setEchec(resultat);
  }

  return (
    <div className="flex flex-col items-start gap-2">
      <Button
        variant={principal ? "primary" : "secondary"}
        size="lg"
        aria-label={enCours ? undefined : description}
        loading={enCours}
        loadingText="Ouverture…"
        onClick={() => void lancer()}
      >
        <Download aria-hidden="true" className="size-4.5" />
        {libelle}
      </Button>
      {echec ? (
        <div
          role="alert"
          className="flex flex-col gap-1 rounded-md bg-danger-fond px-3.5 py-2.5 text-small text-danger"
        >
          {echec.message}
          {echec.requestId ? (
            <ReferenceSupport requestId={echec.requestId} />
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
