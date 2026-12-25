import * as React from "react";
import {
  CLASSES_CONTOUR_CHAMP,
  CLASSES_HAUTEUR_CHAMP,
} from "@/components/ui/champ-classes";
import { cn } from "@/lib/utils";

/**
 * Champ de saisie du design system. Lecture seule : fond gris, contour
 * pointillé. Erreur : `aria-invalid`, posé par `FormField`.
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
        "flex w-full px-3.5 placeholder:text-texte-3",
        CLASSES_HAUTEUR_CHAMP,
        CLASSES_CONTOUR_CHAMP,
        "read-only:border-dashed read-only:bg-structure read-only:text-texte-2",
        className,
      )}
      {...props}
    />
  );
}
