import * as React from "react";
import Link from "next/link";
import { ArrowUpRight } from "lucide-react";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { cn } from "@/lib/utils";

export type ChiffreCle = {
  libelle: string;
  /** Valeur déjà formatée, avec son unité. */
  valeur: React.ReactNode;
  /** Période ou base de calcul : un chiffre sans contexte ne dit rien. */
  contexte: React.ReactNode;
  /** Écran où lire le détail. */
  href?: string;
  /** Couleur du sujet ; sinon, dans l'ordre de la rangée. */
  aplat?: Aplat;
};

/* L'ordre alterne chaud et froid : deux voisins ne se confondent pas. */
const RANGEE: readonly Aplat[] = ["menthe", "beurre", "lilas", "ciel"];

/** Deux à quatre chiffres sur une rangée, chacun sur son aplat. */
export function ChiffresCles({
  chiffres,
  className,
}: {
  chiffres: readonly ChiffreCle[];
  className?: string;
}) {
  return (
    <dl
      className={cn(
        "grid gap-3 sm:grid-cols-[repeat(auto-fit,minmax(min(100%,13.5rem),1fr))]",
        className,
      )}
    >
      {chiffres.map(({ libelle, valeur, contexte, href, aplat }, rang) => (
        <div
          key={libelle}
          className={cn(
            "group/chiffre @container relative flex min-h-32 min-w-0 flex-col rounded-xl p-5",
            href &&
              "transition-transform duration-200 ease-out hover:-translate-y-0.5 active:translate-y-0",
            APLATS[aplat ?? RANGEE[rang % RANGEE.length]!],
          )}
        >
          <dt className="flex items-start justify-between gap-2 text-small font-semibold">
            {href ? (
              <>
                <Link
                  href={href}
                  className="after:absolute after:inset-0 after:rounded-xl"
                >
                  {libelle}
                </Link>
                <span
                  aria-hidden="true"
                  className="-mt-1.5 -mr-1.5 inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1 transition-transform duration-200 ease-out group-hover/chiffre:rotate-45"
                >
                  <ArrowUpRight strokeWidth={1.9} className="size-4.5" />
                </span>
              </>
            ) : (
              libelle
            )}
          </dt>
          <dd className="mt-auto pt-3">
            <GrandChiffre>{valeur}</GrandChiffre>
          </dd>
          <dd className="text-caption">{contexte}</dd>
        </div>
      ))}
    </dl>
  );
}
