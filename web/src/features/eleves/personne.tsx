import { Initiales } from "@/components/patterns/initiales";
import { cn } from "@/lib/utils";

/**
 * Personne en tête de ligne d'un `Tableau` : sa pastille, puis son nom. Sous
 * 768 px, la pastille tient toute la hauteur de la ligne ; la place lui est
 * faite par `LIGNES_DE_PERSONNES`, à poser sur le tableau.
 */
export function Personne({ nom, className }: { nom: string; className?: string }) {
  return (
    <span className={cn("flex min-w-0 items-center gap-3", className)}>
      <Initiales
        nom={nom}
        className="max-md:absolute max-md:top-1/2 max-md:left-0 max-md:-translate-y-1/2"
      />
      <span className="min-w-0">{nom}</span>
    </span>
  );
}

export const LIGNES_DE_PERSONNES = "max-md:[&_li>div:first-child]:pl-12";
