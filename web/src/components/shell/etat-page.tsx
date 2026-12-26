import * as React from "react";
import { cn } from "@/lib/utils";

export type EtatPageProps = {
  titre: string;
  children: React.ReactNode;
  /** Au moins une issue : aucun écran n'est un cul-de-sac. */
  actions: React.ReactNode;
  className?: string;
};

/** Page d'état (404, 403, 500, session) : une cause, une issue. */
export function EtatPage({ titre, children, actions, className }: EtatPageProps) {
  return (
    <div
      className={cn(
        "flex min-h-[60dvh] flex-col justify-center px-4 py-12 md:px-6 xl:px-8",
        className,
      )}
    >
      <div className="flex max-w-dialog-md flex-col gap-3">
        <h1 className="text-heading font-semibold text-balance">{titre}</h1>
        <div className="flex flex-col gap-2 text-body text-texte-2">
          {children}
        </div>
        <div className="mt-3 flex flex-wrap gap-2">{actions}</div>
      </div>
    </div>
  );
}
