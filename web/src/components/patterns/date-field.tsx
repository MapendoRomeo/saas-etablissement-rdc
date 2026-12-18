import * as React from "react";
import { Input } from "@/components/ui/input";

export type DateFieldProps = Omit<React.ComponentProps<"input">, "type">;

/**
 * Saisie de date (guide frontend § B.4) : calendrier natif et saisie clavier
 * au format JJ/MM/AAAA en locale française ; la valeur échangée avec le
 * formulaire est la date ISO `yyyy-mm-dd`. Le fuseau d'affichage reste
 * `Africa/Kinshasa` (voir `formatDate`, `formatLongDate` dans `@/lib/format`).
 *
 * À utiliser dans un `FormField` pour le label et les erreurs
 * (ex. « La date de fin doit être postérieure à la date de début. »).
 */
export function DateField({ className, ...props }: DateFieldProps) {
  return (
    <Input
      type="date"
      className={className}
      {...props}
    />
  );
}
