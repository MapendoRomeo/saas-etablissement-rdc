import * as React from "react";
import Link from "next/link";
import { ChevronRight, type LucideIcon } from "lucide-react";
import { decouperChiffre } from "@/components/patterns/grand-chiffre";
import { cn } from "@/lib/utils";

const TONS = {
  neutre: "bg-structure text-texte-2",
  info: "bg-info-fond text-info",
  succes: "bg-succes-fond text-succes",
  alerte: "bg-alerte-fond text-alerte",
  danger: "bg-danger-fond text-danger",
} as const;

export type TonLigne = keyof typeof TONS;

/** Icône d'un état ou d'un objet, dans son rond : elle se repère de loin. */
export function RondIcone({
  icone: Icone,
  ton = "neutre",
  className,
}: {
  icone: LucideIcon;
  ton?: TonLigne;
  className?: string;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex size-11 shrink-0 items-center justify-center rounded-full",
        TONS[ton],
        className,
      )}
    >
      <Icone strokeWidth={1.9} className="size-5.5" />
    </span>
  );
}

export type LigneProps = {
  titre: React.ReactNode;
  detail?: React.ReactNode;
  /** À droite : note, montant ou état, en chiffres tabulaires. */
  valeur?: React.ReactNode;
  icone?: LucideIcon;
  /** La couleur signale l'exception ; le titre la dit toujours en mots. */
  ton?: TonLigne;
  /** Sous le texte : bouton, commentaire, échéancier. */
  children?: React.ReactNode;
};

/**
 * Ligne de liste au format téléphone : titre 17, détail 14, valeur à droite.
 * Plus grande que la ligne de l'équipe : l'espace famille se lit d'abord sur un
 * petit écran, parfois par des lecteurs peu habitués.
 */
export function Ligne({
  titre,
  detail,
  valeur,
  icone,
  ton = "neutre",
  children,
}: LigneProps) {
  return (
    <li className="border-b border-separateur py-3.5 last:border-b-0">
      <div className="flex items-center gap-3.5">
        {icone ? <RondIcone icone={icone} ton={ton} /> : null}
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="text-headline font-semibold text-texte-1">
            {titre}
          </span>
          {detail ? (
            <span className="text-small text-texte-2">{detail}</span>
          ) : null}
        </div>
        {valeur ? (
          <span className="shrink-0 text-right text-headline font-semibold text-texte-1 tabular">
            {valeur}
          </span>
        ) : null}
      </div>
      {children}
    </li>
  );
}

/**
 * Un chiffre dans une ligne ou dans un anneau : le nombre, puis son unité plus
 * petite. `GrandChiffre` impose la taille du chiffre unique d'un écran ; ici
 * elle vient de la classe reçue.
 */
export function Valeur({
  children,
  className,
}: {
  /** Valeur déjà formatée, unité comprise. */
  children: string;
  className?: string;
}) {
  const [nombre, unite] = decouperChiffre(children);
  return (
    <span className={cn("font-semibold whitespace-nowrap tabular", className)}>
      {nombre}
      {unite ? (
        <span className="text-[0.6em] font-medium tracking-normal">
          {"\u00a0"}
          {unite}
        </span>
      ) : null}
    </span>
  );
}

const FONDS_ACTION = {
  info: "bg-info-fond text-info",
  alerte: "bg-alerte-fond text-alerte",
  danger: "bg-danger-fond text-danger",
} as const;

export type LigneActionProps = {
  icone: LucideIcon;
  ton: keyof typeof FONDS_ACTION;
  titre: string;
  detail: string;
  href: string;
};

/** Ce qui demande un geste : toute la ligne mène à l'endroit où le faire. */
export function LigneAction({
  icone: Icone,
  ton,
  titre,
  detail,
  href,
}: LigneActionProps) {
  return (
    <li
      className={cn(
        "group/action relative flex min-h-17 items-center gap-3.5 rounded-lg p-3 pr-3.5",
        FONDS_ACTION[ton],
      )}
    >
      <span
        aria-hidden="true"
        className="inline-flex size-11 shrink-0 items-center justify-center rounded-full bg-fond"
      >
        <Icone strokeWidth={1.9} className="size-5.5" />
      </span>
      <div className="flex min-w-0 flex-1 flex-col">
        <Link
          href={href}
          className="text-headline font-semibold text-texte-1 after:absolute after:inset-0 after:rounded-lg"
        >
          {titre}
        </Link>
        <span className="text-small text-texte-2">{detail}</span>
      </div>
      <ChevronRight
        aria-hidden="true"
        className="size-5 shrink-0 transition-transform duration-200 ease-out group-hover/action:translate-x-0.5"
      />
    </li>
  );
}

/** Squelette de lignes, aux dimensions réelles. */
export function SqueletteLignes({
  lignes = 4,
  libelle,
}: {
  lignes?: number;
  libelle: string;
}) {
  return (
    <div role="status" aria-busy="true" className="differe">
      <span className="sr-only">{libelle}</span>
      <div aria-hidden="true">
        {Array.from({ length: lignes }, (_, index) => (
          <div
            key={index}
            className="flex min-h-18 items-center gap-3.5 border-b border-separateur last:border-b-0"
          >
            <div className="size-11 shrink-0 rounded-full bg-survol" />
            <div className="flex flex-1 flex-col gap-2">
              <div className="h-4 w-2/3 rounded-full bg-survol" />
              <div className="h-3.5 w-1/3 rounded-full bg-survol" />
            </div>
            <div className="h-4 w-14 rounded-full bg-survol" />
          </div>
        ))}
      </div>
    </div>
  );
}

/** Squelette de cahiers ou d'aplats : la place exacte de ce qui arrive. */
export function SqueletteAplats({
  nombre = 3,
  libelle,
  className = "h-72",
}: {
  nombre?: number;
  libelle: string;
  /** Hauteur d'un aplat. */
  className?: string;
}) {
  return (
    <div role="status" aria-busy="true" className="differe">
      <span className="sr-only">{libelle}</span>
      <div
        aria-hidden="true"
        className="grid gap-4 md:grid-cols-[repeat(auto-fit,minmax(20rem,1fr))]"
      >
        {Array.from({ length: nombre }, (_, index) => (
          <div key={index} className={cn("rounded-xl bg-structure", className)} />
        ))}
      </div>
    </div>
  );
}
