"use client";

import * as React from "react";
import { ChevronDown } from "lucide-react";
import { CLASSES_CONTOUR_CHAMP } from "@/components/ui/champ-classes";
import { cn } from "@/lib/utils";

export type SelecteurNatifProps = {
  libelle: string;
  valeur: string;
  options: readonly { valeur: string; libelle: string }[];
  surChangement: (valeur: string) => void;
};

/**
 * Liste déroulante du navigateur, en capsule : sur un téléphone elle ouvre la
 * roue ou le menu du système, sans JavaScript supplémentaire.
 */
export function SelecteurNatif({
  libelle,
  valeur,
  options,
  surChangement,
}: SelecteurNatifProps) {
  const id = React.useId();
  return (
    <div className="flex items-center gap-3">
      <label htmlFor={id} className="text-small font-semibold text-texte-1">
        {libelle}
      </label>
      <div className="relative min-w-0 flex-1 md:flex-none">
        <select
          id={id}
          value={valeur}
          onChange={(evenement) => surChangement(evenement.target.value)}
          className={cn(
            CLASSES_CONTOUR_CHAMP,
            "h-11 w-full appearance-none truncate rounded-full pr-10 pl-4 text-body font-medium md:w-60 md:text-small",
          )}
        >
          {options.map((option) => (
            <option key={option.valeur} value={option.valeur}>
              {option.libelle}
            </option>
          ))}
        </select>
        <ChevronDown
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 right-3.5 size-4.5 -translate-y-1/2 text-texte-2"
        />
      </div>
    </div>
  );
}
