"use client";

import { useController } from "react-hook-form";
import { Checkbox } from "@/components/ui/checkbox";

export type CaseOption = { valeur: string; libelle: string; detail?: string };

/** Plusieurs choix dans une liste courte ; la valeur du champ est un tableau. */
export function ChampCases({
  nom,
  libelle,
  aide,
  options,
  aucun,
}: {
  nom: string;
  libelle: string;
  aide?: string;
  options: readonly CaseOption[];
  /** Affiché quand il n'y a encore rien à cocher. */
  aucun: string;
}) {
  const { field, fieldState } = useController({ name: nom });
  const choisies = (field.value ?? []) as string[];
  return (
    <fieldset className="flex flex-col gap-1.5">
      <legend className="pb-1.5 text-small font-medium">{libelle}</legend>
      {options.length === 0 ? (
        <p className="text-small text-texte-2">{aucun}</p>
      ) : (
        <div className="flex flex-col">
          {options.map((option) => (
            <label
              key={option.valeur}
              className="flex min-h-11 cursor-pointer items-center gap-3 text-small md:min-h-9 pointer-coarse:min-h-11"
            >
              <Checkbox
                checked={choisies.includes(option.valeur)}
                onCheckedChange={(coche) =>
                  field.onChange(
                    coche === true
                      ? [...choisies, option.valeur]
                      : choisies.filter((valeur) => valeur !== option.valeur),
                  )
                }
                onBlur={field.onBlur}
              />
              <span>
                {option.libelle}
                {option.detail ? (
                  <span className="text-texte-2"> · {option.detail}</span>
                ) : null}
              </span>
            </label>
          ))}
        </div>
      )}
      {fieldState.error ? (
        <p role="alert" className="text-caption text-danger">
          {fieldState.error.message}
        </p>
      ) : aide ? (
        <p className="text-caption text-texte-2">{aide}</p>
      ) : null}
    </fieldset>
  );
}
