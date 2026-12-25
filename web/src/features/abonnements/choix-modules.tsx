"use client";

import * as React from "react";
import { Checkbox } from "@/components/ui/checkbox";
import type { ModuleCatalogue } from "@/features/abonnements/types";

/** Modules facultatifs à cocher ; ceux qui sont toujours inclus sont nommés. */
export function ChoixModules({
  catalogue,
  choisis,
  surChangement,
}: {
  catalogue: readonly ModuleCatalogue[];
  choisis: readonly string[];
  surChangement: (codes: string[]) => void;
}) {
  const prefixe = React.useId();
  const toujours = catalogue.filter((module) => module.core);
  const facultatifs = catalogue.filter((module) => !module.core);
  return (
    <div role="group" aria-label="Modules inclus" className="flex flex-col gap-3">
      <p className="text-caption text-texte-2">
        Toujours inclus : {toujours.map((module) => module.name).join(", ")}.
      </p>
      {facultatifs.map((module) => {
        const id = `${prefixe}${module.code}`;
        return (
          <div key={module.code} className="flex items-start gap-3">
            <Checkbox
              id={id}
              checked={choisis.includes(module.code)}
              onCheckedChange={(coche) =>
                surChangement(
                  coche === true
                    ? [...choisis, module.code]
                    : choisis.filter((code) => code !== module.code),
                )
              }
              aria-describedby={`${id}-aide`}
            />
            <div className="flex flex-col gap-0.5">
              <label htmlFor={id} className="text-small font-medium">
                {module.name}
              </label>
              <p id={`${id}-aide`} className="text-caption text-texte-2">
                {module.description}
              </p>
            </div>
          </div>
        );
      })}
    </div>
  );
}
