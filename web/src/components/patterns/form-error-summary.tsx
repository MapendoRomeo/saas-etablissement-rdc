"use client";

import * as React from "react";
import { CircleAlert } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Résumé des erreurs en tête de formulaire (guide frontend § B.7, § G.1,
 * UX § 9.6) : focusable par programme (`tabIndex={-1}`, rôle `alert`) pour
 * être annoncé après une soumission invalide, chaque entrée ramène le focus
 * sur son champ.
 */
export type FormErrorSummaryItem = {
  /** Identifiant du contrôle en erreur (`id` du champ). */
  fieldId: string;
  /** Libellé du champ (ex. « Nom de l'élève »). */
  label?: string;
  message: string;
};

export type FormErrorSummaryProps = React.ComponentProps<"div"> & {
  errors: FormErrorSummaryItem[];
  title?: string;
};

const FOCALISABLE =
  "input, select, textarea, button, [tabindex], [contenteditable]";

/** Un groupe (boutons radio) ne prend pas le focus : son choix, si. */
function focaliserChamp(cible: HTMLElement) {
  const controle = cible.matches(FOCALISABLE)
    ? cible
    : (cible.querySelector<HTMLElement>("input:checked") ??
      cible.querySelector<HTMLElement>(FOCALISABLE));
  controle?.focus();
  cible.scrollIntoView?.({ block: "center" });
}

export function FormErrorSummary({
  errors,
  title = "Le formulaire contient des erreurs.",
  className,
  ...props
}: FormErrorSummaryProps) {
  if (errors.length === 0) return null;

  return (
    <div
      role="alert"
      tabIndex={-1}
      data-slot="form-error-summary"
      className={cn(
        "flex flex-col gap-2 rounded-lg bg-danger-fond p-4 text-small text-texte-1",
        className,
      )}
      {...props}
    >
      <p className="flex items-start gap-2.5 font-semibold text-danger">
        <CircleAlert
          aria-hidden="true"
          strokeWidth={1.9}
          className="size-5 shrink-0"
        />
        <span>{title}</span>
      </p>
      <ul className="flex list-disc flex-col gap-1 pl-11.5">
        {errors.map((error, index) => (
          <li key={`${error.fieldId}-${index}`}>
            <a
              href={`#${error.fieldId}`}
              onClick={(event) => {
                const target = document.getElementById(error.fieldId);
                if (!target) return;
                event.preventDefault();
                focaliserChamp(target);
              }}
              className="text-small underline underline-offset-2 hover:text-danger"
            >
              {error.label ? `${error.label} : ${error.message}` : error.message}
            </a>
          </li>
        ))}
      </ul>
    </div>
  );
}
