"use client";

import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * Barre flottante d'une grille de saisie ou d'un long formulaire : l'état à
 * gauche (« 25 sur 28 · 3 manquantes »), l'action à droite.
 */
export function BarreActions({
  resume,
  children,
  className,
}: {
  /** Avancement ; annoncé poliment à chaque changement. */
  resume?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      data-coque="actions"
      className={cn(
        "sticky bottom-3 z-20 flex min-h-16 flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-xl bg-eleve py-3 pr-3 pl-5 shadow-menu",
        // Sans état à dire, la barre se réduit à ses boutons.
        !resume && "min-h-0 w-fit self-end p-2",
        className,
      )}
    >
      <p
        role="status"
        className="text-small font-medium text-texte-1 tabular empty:sr-only"
      >
        {resume}
      </p>
      <div className="ml-auto flex flex-wrap items-center gap-2">{children}</div>
    </div>
  );
}

/**
 * Avertit avant de fermer ou recharger l'onglet tant qu'une saisie n'est pas
 * enregistrée.
 */
export function useAvertissementSortie(actif: boolean): void {
  React.useEffect(() => {
    if (!actif) return;
    const retenir = (evenement: BeforeUnloadEvent) => evenement.preventDefault();
    window.addEventListener("beforeunload", retenir);
    return () => window.removeEventListener("beforeunload", retenir);
  }, [actif]);
}
