"use client";

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { useInvalider, type ErreurApi } from "@/lib/api/requetes";

export const CONFLIT_VERSION = "VERSION_CONFLICT";

/**
 * Pour une action sans saisie (archiver, retirer) : relit les données si la
 * version est périmée, et un second essai suffit.
 */
export function useRelecture(): (erreur: ErreurApi) => void {
  const invalider = useInvalider();
  return React.useCallback(
    ({ code }) => {
      if (code === CONFLIT_VERSION) void invalider("/academics");
    },
    [invalider],
  );
}

/**
 * Quelqu'un d'autre a enregistré pendant la saisie. Relire les données change
 * la version de l'élément, donc la clé du formulaire, qui repart à neuf.
 */
export function VersionPerimee({
  erreur,
  chemin = "/academics",
}: {
  erreur: ErreurApi | null;
  /** Ce qui se relit pour connaître la version actuelle. */
  chemin?: string;
}) {
  const invalider = useInvalider();
  const [enCours, setEnCours] = React.useState(false);
  if (erreur?.code !== CONFLIT_VERSION) return null;
  return (
    <Alerte
      ton="attention"
      titre="Cet élément a changé pendant votre saisie."
      action={
        <Button
          variant="secondary"
          loading={enCours}
          loadingText="Chargement…"
          onClick={() => {
            setEnCours(true);
            void invalider(chemin).finally(() => setEnCours(false));
          }}
        >
          Charger la version actuelle
        </Button>
      }
    >
      Votre saisie n&apos;est pas enregistrée. Notez-la : la version actuelle la
      remplacera.
    </Alerte>
  );
}
