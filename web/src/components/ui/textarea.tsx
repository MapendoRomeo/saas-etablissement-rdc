import * as React from "react";
import { CLASSES_CONTOUR_CHAMP } from "@/components/ui/champ-classes";
import { cn } from "@/lib/utils";

/** Zone de texte — mêmes états que `Input`. */
export function Textarea({
  className,
  ...props
}: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "flex min-h-24 w-full px-3.5 py-2.5 placeholder:text-texte-3",
        CLASSES_CONTOUR_CHAMP,
        "read-only:border-dashed read-only:bg-structure read-only:text-texte-2",
        className,
      )}
      {...props}
    />
  );
}
