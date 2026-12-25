"use client";

import * as React from "react";
import {
  FormField,
  type FieldControlProps,
} from "@/components/patterns/form-field";
import { cn } from "@/lib/utils";

const LONGUEUR = 6;
const CASES = Array.from({ length: LONGUEUR }, (_, rang) => rang);

/**
 * Code à 6 chiffres : un seul champ, donc collage et remplissage automatique
 * intacts, montré en six grandes cases. La case attendue porte le focus.
 */
export function ChampCode({
  id,
  valeur,
  onChange,
  erreur,
  disabled,
}: {
  id: string;
  valeur: string;
  onChange: (valeur: string) => void;
  erreur?: string;
  disabled: boolean;
}) {
  const attendue = Math.min(valeur.length, LONGUEUR - 1);
  return (
    <FormField id={id} label="Code à 6 chiffres" required error={erreur}>
      {(controlProps: FieldControlProps) => (
        <div className="group/code relative">
          <div aria-hidden="true" className="grid grid-cols-6 gap-1.5 md:gap-2">
            {CASES.map((rang) => (
              <span
                key={rang}
                data-attendue={rang === attendue || undefined}
                className={cn(
                  "tabular flex h-17 items-center justify-center rounded-md border bg-fond text-display font-semibold text-texte-1 md:h-18",
                  erreur ? "border-danger" : "border-bordure-champ",
                  disabled
                    ? "border-separateur bg-structure text-texte-2"
                    : "group-hover/code:border-texte-2",
                  "group-focus-within/code:data-attendue:border-action group-focus-within/code:data-attendue:shadow-[0_0_0_4px_var(--selection)] group-focus-within/code:data-attendue:outline-2 group-focus-within/code:data-attendue:-outline-offset-1 group-focus-within/code:data-attendue:outline-action",
                )}
              >
                {valeur[rang] ?? ""}
              </span>
            ))}
          </div>
          <input
            {...controlProps}
            type="text"
            name={id}
            inputMode="numeric"
            autoComplete="one-time-code"
            autoCapitalize="none"
            spellCheck={false}
            maxLength={LONGUEUR}
            value={valeur}
            onChange={(event) => onChange(event.target.value)}
            onSelect={(event) => {
              // Le curseur est invisible : il reste au bout de la saisie. Une
              // sélection (tout effacer, remplacer) n'est pas touchée.
              const champ = event.currentTarget;
              const fin = champ.value.length;
              if (
                champ.selectionStart === champ.selectionEnd &&
                champ.selectionStart !== fin
              ) {
                champ.setSelectionRange(fin, fin);
              }
            }}
            disabled={disabled}
            className="absolute inset-0 size-full cursor-text rounded-md bg-transparent text-transparent caret-transparent outline-none selection:bg-transparent disabled:cursor-not-allowed"
          />
        </div>
      )}
    </FormField>
  );
}
