"use client";

import * as React from "react";
import { CircleAlert } from "lucide-react";
import { Input } from "@/components/ui/input";
import { getGradeError } from "@/lib/format";
import { cn } from "@/lib/utils";

export type GradeFieldProps = Omit<
  React.ComponentProps<"input">,
  "type" | "inputMode" | "value" | "defaultValue"
> & {
  value?: string;
  defaultValue?: string;
  /** Barème maximal (20 par défaut). */
  max?: number;
  /** Affiche le message d'erreur sous le champ (true par défaut). */
  showError?: boolean;
};

/**
 * Saisie de note (guide frontend § B.4) : accepte `,` et `.`, valide
 * immédiatement la borne 0 à `max` et affiche la note au format français
 * `14,5 / 20`. Message d'erreur : « La note doit être comprise entre 0 et 20. ».
 *
 * En usage dans un formulaire, passer `showError={false}` si l'erreur est
 * affichée par le `FormField` parent.
 */
export function GradeField({
  value,
  defaultValue = "",
  onChange,
  max = 20,
  showError = true,
  id,
  className,
  "aria-invalid": ariaInvalid,
  "aria-describedby": ariaDescribedBy,
  ...props
}: GradeFieldProps) {
  const isControlled = value !== undefined;
  const [uncontrolledValue, setUncontrolledValue] = React.useState(defaultValue);
  const currentValue = isControlled ? (value ?? "") : uncontrolledValue;

  const error = getGradeError(currentValue, max);
  const visibleError = showError ? error : null;
  const errorId = visibleError && id ? `${id}-error` : undefined;
  const describedBy =
    [ariaDescribedBy, errorId].filter(Boolean).join(" ") || undefined;

  function handleChange(event: React.ChangeEvent<HTMLInputElement>) {
    if (!isControlled) setUncontrolledValue(event.target.value);
    onChange?.(event);
  }

  return (
    <div className="flex flex-col gap-1">
      <div className="relative">
        <Input
          {...props}
          id={id}
          type="text"
          inputMode="decimal"
          autoComplete="off"
          placeholder="0,00"
          {...(isControlled ? { value: currentValue } : { defaultValue })}
          onChange={handleChange}
          aria-invalid={error ? true : ariaInvalid}
          aria-describedby={describedBy}
          className={cn("pr-14 text-right tabular", className)}
        />
        <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-small font-medium text-neutral-700">
          / {max}
        </span>
      </div>
      {visibleError ? (
        <p
          id={errorId}
          role="alert"
          className="flex items-start gap-1 text-caption text-danger-600"
        >
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          <span>{visibleError}</span>
        </p>
      ) : null}
    </div>
  );
}
