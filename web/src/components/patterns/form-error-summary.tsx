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
        "flex flex-col gap-2 rounded-md border border-danger-600 bg-danger-bg px-4 py-3 text-small text-neutral-950 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus",
        className,
      )}
      {...props}
    >
      <p className="flex items-start gap-2 font-semibold text-danger-600">
        <CircleAlert aria-hidden="true" className="mt-0.5 size-5 shrink-0" />
        <span>{title}</span>
      </p>
      <ul className="flex list-disc flex-col gap-1 pl-7">
        {errors.map((error, index) => (
          <li key={`${error.fieldId}-${index}`}>
            <a
              href={`#${error.fieldId}`}
              onClick={(event) => {
                const target = document.getElementById(error.fieldId);
                if (!target) return;
                event.preventDefault();
                target.focus();
                target.scrollIntoView?.({ block: "center" });
              }}
              className="text-small text-danger-600 underline underline-offset-2 transition-colors hover:text-neutral-950 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus"
            >
              {error.label ? `${error.label} : ${error.message}` : error.message}
            </a>
          </li>
        ))}
      </ul>
    </div>
  );
}
