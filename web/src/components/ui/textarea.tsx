import * as React from "react";
import { cn } from "@/lib/utils";

/** Zone de texte tokenisée — mêmes états que `Input` (guide frontend § B.3). */
export function Textarea({
  className,
  ...props
}: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        [
          "flex min-h-24 w-full rounded-sm border border-neutral-200 bg-surface px-3 py-2 text-body text-neutral-950 transition-colors",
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
