import type { ReactNode } from "react";
import {
  APLATS,
  aplatDe,
  aplatMatiere,
  type Aplat,
} from "@/components/patterns/aplats";
import { cn } from "@/lib/utils";

/* Deux années d'études voisines ne se confondent pas. */
const ANNEES: readonly Aplat[] = [
  "menthe",
  "ciel",
  "lilas",
  "beurre",
  "rose",
  "peche",
  "sauge",
];

/** Une année d'études, une couleur : les classes parallèles la partagent. */
export function aplatAnnee(grade: string): Aplat {
  const rang = Number(/^\d+/.exec(grade)?.[0] ?? 0);
  return rang > 0 ? ANNEES[(rang - 1) % ANNEES.length]! : aplatDe(grade);
}

/**
 * Une matière dans une liste : son cahier, à sa couleur. Le nom est toujours
 * écrit à côté.
 */
export function CahierMatiere({
  nom,
  eteinte = false,
  className,
}: {
  nom: string;
  /** Matière désactivée ou cours retiré : la couverture est hachurée. */
  eteinte?: boolean;
  className?: string;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative inline-flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-sm pl-1.5 text-caption font-semibold select-none",
        "before:absolute before:inset-y-0 before:left-0 before:w-1.5 before:bg-current before:opacity-30",
        eteinte ? "bg-structure text-texte-3" : APLATS[aplatMatiere(nom)],
        className,
      )}
    >
      {eteinte ? <span className="hachure absolute inset-0 opacity-25" /> : null}
      <span className="relative">{nom.trim().slice(0, 2)}</span>
    </span>
  );
}

/** Le cahier, puis le nom de la matière. */
export function NomMatiere({
  nom,
  eteinte,
  children,
}: {
  nom: string;
  eteinte?: boolean;
  /** À la place du nom seul : bouton, précision. */
  children?: ReactNode;
}) {
  return (
    <span className="flex min-w-0 items-center gap-3">
      <CahierMatiere nom={nom} eteinte={eteinte} />
      {children ?? <span className="min-w-0 font-semibold">{nom}</span>}
    </span>
  );
}
