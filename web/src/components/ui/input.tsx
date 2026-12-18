import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * Champ de saisie du design system (guide frontend § B.3).
 * États : normal, survol, focus (bordure brand.700 + anneau global), désactivé,
 * lecture seule (fond neutral.50, bordure pointillée), erreur (`aria-invalid`).
 */
export function Input({
  className,
  type = "text",
  ...props
}: React.ComponentProps<"input">) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        [
          "flex h-11 w-full rounded-sm border border-neutral-200 bg-surface px-3 text-body text-neutral-950 transition-colors md:h-10",
          "placeholder:text-neutral-500 hover:border-neutral-500 focus:border-brand-700",
          "disabled:cursor-not-allowed disabled:border-neutral-200 disabled:bg-neutral-100 disabled:text-neutral-700",
          "read-only:border-dashed read-only:bg-neutral-50 read-only:text-neutral-700",
          "aria-invalid:border-danger-600 aria-invalid:focus:border-danger-600",
        ].join(" "),
        className,
      )}
      {...props}
    />
  );
}
