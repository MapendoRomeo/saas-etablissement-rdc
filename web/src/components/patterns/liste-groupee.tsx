import * as React from "react";
import Link from "next/link";
import { ChevronRight, type LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

export type ListeGroupeeProps = {
  /** Titre court du groupe, ou nom annoncé si `titreMasque`. */
  titre: string;
  titreMasque?: boolean;
  /** Précision sous le groupe. */
  aide?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
};

/**
 * Lignes de même nature regroupées sous un titre : réglages, éléments à
 * traiter, tuteurs… Pour des données à comparer en colonnes, un `Tableau`.
 */
export function ListeGroupee({
  titre,
  titreMasque = false,
  aide,
  children,
  className,
}: ListeGroupeeProps) {
  const id = React.useId();
  return (
    <section aria-labelledby={id} className={cn("flex flex-col", className)}>
      <h2
        id={id}
        className={titreMasque ? "sr-only" : "pb-2 text-title font-semibold"}
      >
        {titre}
      </h2>
      <ul className="flex flex-col">{children}</ul>
      {aide ? <p className="pt-2 text-caption text-texte-2">{aide}</p> : null}
    </section>
  );
}

export type LigneListeProps = {
  titre: React.ReactNode;
  detail?: React.ReactNode;
  /** À droite : valeur, statut ou commande. */
  valeur?: React.ReactNode;
  icone?: LucideIcon;
  /** Rend toute la ligne cliquable. */
  href?: string;
  /** Commandes propres à la ligne, au-dessus du lien. */
  actions?: React.ReactNode;
};

export function LigneListe({
  titre,
  detail,
  valeur,
  icone: Icone,
  href,
  actions,
}: LigneListeProps) {
  return (
    <li
      className={cn(
        "relative -mx-3 flex min-h-14 items-center gap-3.5 rounded-lg px-3 py-2.5 transition-colors",
        // Trait entre deux lignes, effacé autour de la ligne survolée.
        "not-last:after:absolute not-last:after:inset-x-3 not-last:after:bottom-0 not-last:after:border-b not-last:after:border-separateur",
        href && "hover:bg-structure active:bg-survol",
      )}
    >
      {Icone ? (
        <span
          aria-hidden="true"
          className="inline-flex size-9 shrink-0 items-center justify-center rounded-md bg-toile text-encre-toile"
        >
          <Icone strokeWidth={1.75} className="size-4.5" />
        </span>
      ) : null}
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="text-small font-semibold text-texte-1">
          {href ? (
            <Link href={href} className="after:absolute after:inset-0">
              {titre}
            </Link>
          ) : (
            titre
          )}
        </span>
        {detail ? (
          <span className="text-caption text-texte-2">{detail}</span>
        ) : null}
      </div>
      {valeur ? (
        <span className="shrink-0 text-small text-texte-2 tabular">
          {valeur}
        </span>
      ) : null}
      {actions ? <div className="relative z-1 shrink-0">{actions}</div> : null}
      {href && !actions ? (
        <ChevronRight
          aria-hidden="true"
          className="size-4 shrink-0 text-texte-3"
        />
      ) : null}
    </li>
  );
}
