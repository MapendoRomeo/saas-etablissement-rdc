"use client";

import * as React from "react";
import * as CheckboxPrimitive from "@radix-ui/react-checkbox";
import { cn } from "@/lib/utils";

/**
 * Case à cocher (Radix Checkbox) — coché, non coché, indéterminé, désactivé,
 * focus visible et erreur (`aria-invalid`). La case se remplit aussitôt ; seul
 * le signe se trace, en 160 ms.
 */
export function Checkbox({
  className,
  ...props
}: React.ComponentProps<typeof CheckboxPrimitive.Root>) {
  return (
    <CheckboxPrimitive.Root
      data-slot="checkbox"
      className={cn(
        [
          // Le pseudo-élément porte la cible à 44 px sans agrandir la case.
          "group relative size-5.5 shrink-0 rounded-[7px] border-[1.5px] border-bordure-champ bg-fond text-sur-bouton after:absolute after:-inset-3",
          "hover:border-action disabled:cursor-not-allowed disabled:opacity-50",
          "data-[state=checked]:border-bouton data-[state=checked]:bg-bouton",
          "data-[state=indeterminate]:border-bouton data-[state=indeterminate]:bg-bouton",
          "aria-invalid:border-danger",
        ].join(" "),
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator className="flex items-center justify-center">
        <svg
          aria-hidden="true"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="2.25"
          strokeLinecap="round"
          strokeLinejoin="round"
          className="size-4 [&>path]:animate-coche [&>path]:[animation-delay:0ms] [&>path]:[animation-duration:160ms]"
        >
          <path
            d="M3.5 8.5l3 3 6-6.5"
            pathLength="1"
            strokeDasharray="1"
            className="group-data-[state=indeterminate]:hidden"
          />
          <path
            d="M4 8h8"
            pathLength="1"
            strokeDasharray="1"
            className="hidden group-data-[state=indeterminate]:block"
          />
        </svg>
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}
