import type { ReactNode } from "react";
import Link from "next/link";
import { ArrowUpRight, type LucideIcon } from "lucide-react";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { cn } from "@/lib/utils";

export type TuileProps = {
  aplat: Aplat;
  titre: string;
  icone?: LucideIcon;
  /** Chiffre principal déjà formaté, unité comprise. */
  valeur?: ReactNode;
  /** Période ou base de calcul : un chiffre sans contexte ne dit rien. */
  detail?: ReactNode;
  /** Écran où lire le détail ; toute la tuile y mène. */
  href?: string;
  /** Sous le chiffre : `Avancement`, `Registre`, courte liste. */
  children?: ReactNode;
  className?: string;
};

/**
 * Aplat de couleur qui porte un sujet : son titre, un grand chiffre, et une
 * flèche ronde si l'on peut aller plus loin. Quatre au plus par écran, sur une
 * même rangée ; jamais une tuile dans une autre.
 */
export function Tuile({
  aplat,
  titre,
  icone: Icone,
  valeur,
  detail,
  href,
  children,
  className,
}: TuileProps) {
  return (
    <div
      className={cn(
        "group/tuile @container relative flex min-w-0 flex-col gap-3 rounded-xl p-5",
        href &&
          "transition-transform duration-200 ease-out hover:-translate-y-0.5 active:translate-y-0",
        APLATS[aplat],
        className,
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <h3 className="flex min-w-0 items-center gap-2 text-small font-semibold">
          {Icone ? (
            <Icone aria-hidden="true" strokeWidth={1.9} className="size-4.5 shrink-0" />
          ) : null}
          {href ? (
            <Link href={href} className="after:absolute after:inset-0 after:rounded-xl">
              {titre}
            </Link>
          ) : (
            titre
          )}
        </h3>
        {href ? (
          <span
            aria-hidden="true"
            className="-mt-1.5 -mr-1.5 inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1 transition-transform duration-200 ease-out group-hover/tuile:rotate-45"
          >
            <ArrowUpRight strokeWidth={1.9} className="size-4.5" />
          </span>
        ) : null}
      </div>
      {valeur !== undefined ? (
        <div className="mt-auto flex flex-col gap-0.5">
          <GrandChiffre>{valeur}</GrandChiffre>
          {detail ? <p className="text-caption">{detail}</p> : null}
        </div>
      ) : detail ? (
        <p className="text-small">{detail}</p>
      ) : null}
      {children}
    </div>
  );
}
