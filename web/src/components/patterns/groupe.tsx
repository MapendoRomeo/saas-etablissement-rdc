import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * Groupe gris (direction artistique § 4) : fond `structure`, ni bordure ni
 * ombre. Réservé aux réglages, au récapitulatif d'un paiement et aux contrôles
 * d'un bulletin ; jamais pour une liste d'objets, jamais imbriqué.
 */
export function Groupe({
  titre,
  aide,
  children,
  className,
}: {
  titre?: string;
  /** Précision sous le groupe. */
  aide?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
}) {
  const id = React.useId();
  return (
    <section
      aria-labelledby={titre ? id : undefined}
      className={cn("flex flex-col gap-2", className)}
    >
      {titre ? (
        <h2 id={id} className="text-title font-semibold">
          {titre}
        </h2>
      ) : null}
      <div data-slot="groupe" className="rounded-xl bg-structure p-5">
        {children}
      </div>
      {aide ? <p className="text-caption text-texte-2">{aide}</p> : null}
    </section>
  );
}
