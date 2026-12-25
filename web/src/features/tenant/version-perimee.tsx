"use client";

import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import type { ErreurApi } from "@/lib/api/requetes";

/** Une autre personne a enregistré entre-temps : repartir de sa version. */
export function VersionPerimee({
  erreur,
  surRechargement,
}: {
  erreur: ErreurApi | null;
  surRechargement: () => void;
}) {
  if (erreur?.code !== "VERSION_CONFLICT") return null;
  return (
    <Alerte
      ton="attention"
      titre="Ces informations ont changé pendant votre saisie."
      action={
        <Button variant="secondary" onClick={surRechargement}>
          Charger la version actuelle
        </Button>
      }
    >
      Votre saisie n&apos;a pas été enregistrée. Notez-la avant de charger la
      version actuelle, qui la remplacera.
    </Alerte>
  );
}
