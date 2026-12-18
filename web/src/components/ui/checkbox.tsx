"use client";

import * as React from "react";
import * as CheckboxPrimitive from "@radix-ui/react-checkbox";
import { Check, Minus } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Case à cocher tokenisée (Radix Checkbox) — états coché, non coché,
 * indéterminé, désactivé, focus visible et erreur (`aria-invalid`).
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
          "group size-5 shrink-0 rounded-sm border border-neutral-200 bg-surface text-surface transition-colors",
          "hover:border-brand-700 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus",
          "disabled:cursor-not-allowed disabled:border-neutral-200 disabled:bg-neutral-100 disabled:opacity-50",
          "data-[state=checked]:border-brand-700 data-[state=checked]:bg-brand-700",
          "data-[state=indeterminate]:border-brand-700 data-[state=indeterminate]:bg-brand-700",
          "aria-invalid:border-danger-600",
        ].join(" "),
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator className="flex items-center justify-center text-current">
        <Check
          aria-hidden="true"
          className="size-4 group-data-[state=indeterminate]:hidden"
        />
        <Minus
          aria-hidden="true"
          className="hidden size-4 group-data-[state=indeterminate]:block"
        />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}
