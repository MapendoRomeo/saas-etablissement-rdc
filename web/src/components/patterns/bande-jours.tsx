"use client";

import * as React from "react";
import { cn } from "@/lib/utils";

export type JourBande = {
  /** Date ISO, ou toute clé stable. */
  cle: string;
  /** « Lun ». */
  court: string;
  /** « 22 », absent pour une semaine type. */
  numero?: string;
  /** Lu en entier : « lundi 22 décembre ». */
  libelle: string;
  /** Un point sous le jour : il s'y passe quelque chose. */
  marque?: boolean;
  desactive?: boolean;
};

/**
 * Semaine en pastilles : le jour choisi est à l'encre. Boutons radio natifs :
 * les flèches passent d'un jour à l'autre.
 */
export function BandeJours({
  libelle,
  jours,
  valeur,
  surChangement,
  className,
}: {
  libelle: string;
  jours: readonly JourBande[];
  valeur: string | null;
  surChangement: (cle: string) => void;
  className?: string;
}) {
  const nom = React.useId();
  return (
    <div
      role="radiogroup"
      aria-label={libelle}
      className={cn("flex gap-1.5 overflow-x-auto py-0.5", className)}
    >
      {jours.map((jour) => (
        <label
          key={jour.cle}
          className={cn(
            "relative flex min-h-14 min-w-12 flex-1 cursor-pointer flex-col items-center justify-center gap-0.5 rounded-lg px-2 text-texte-2 transition-colors select-none hover:bg-survol",
            "has-checked:bg-encre has-checked:text-sur-encre has-focus-visible:outline-3 has-focus-visible:-outline-offset-3 has-focus-visible:outline-action has-checked:has-focus-visible:outline-sur-encre",
            jour.desactive && "cursor-default opacity-45 hover:bg-transparent",
          )}
        >
          <input
            type="radio"
            name={nom}
            value={jour.cle}
            checked={jour.cle === valeur}
            disabled={jour.desactive}
            onChange={() => surChangement(jour.cle)}
            className="sr-only"
            aria-label={jour.libelle}
          />
          <span aria-hidden="true" className="text-micro font-medium">
            {jour.court}
          </span>
          {jour.numero ? (
            <span aria-hidden="true" className="text-headline font-semibold tabular">
              {jour.numero}
            </span>
          ) : null}
          <span
            aria-hidden="true"
            className={cn(
              "size-1 rounded-full bg-current",
              jour.marque ? "opacity-70" : "opacity-0",
            )}
          />
        </label>
      ))}
    </div>
  );
}
