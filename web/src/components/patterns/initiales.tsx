import { APLATS, aplatDe } from "@/components/patterns/aplats";
import { cn } from "@/lib/utils";

const TAILLES = {
  sm: "size-7 text-etiquette",
  md: "size-9 text-caption",
  lg: "size-16 text-title tracking-tight",
} as const;

export type InitialesProps = {
  /** Nom affiché, dans l'ordre nom, post-nom, prénom. */
  nom: string;
  taille?: keyof typeof TAILLES;
  className?: string;
};

/**
 * Pastille d'une personne : ses initiales sur une couleur qui lui reste. Aide à
 * retrouver une ligne ; le nom est toujours écrit à côté.
 */
export function Initiales({ nom, taille = "md", className }: InitialesProps) {
  const mots = nom.trim().split(/\s+/);
  const lettres = `${mots[0]?.[0] ?? ""}${mots.length > 1 ? (mots.at(-1)?.[0] ?? "") : ""}`;
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex shrink-0 items-center justify-center rounded-full font-semibold uppercase select-none",
        TAILLES[taille],
        APLATS[aplatDe(nom)],
        className,
      )}
    >
      {lettres}
    </span>
  );
}
