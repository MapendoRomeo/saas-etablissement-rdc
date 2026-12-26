import { Initiales } from "@/components/patterns/initiales";
import { PhotoEleve } from "@/features/eleves/photo-eleve";
import { cn } from "@/lib/utils";

const PLACE =
  "max-md:absolute max-md:top-1/2 max-md:left-0 max-md:-translate-y-1/2";

/**
 * Personne en tête de ligne d'un `Tableau` : sa photo si c'est un élève qui en a
 * une, sinon sa pastille, puis son nom. Sous
 * 768 px, la pastille tient toute la hauteur de la ligne ; la place lui est
 * faite par `LIGNES_DE_PERSONNES`, à poser sur le tableau.
 */
export function Personne({
  nom,
  eleve,
  className,
}: {
  nom: string;
  eleve?: { id: string; photo_version?: string | null };
  className?: string;
}) {
  return (
    <span className={cn("flex min-w-0 items-center gap-3", className)}>
      {eleve ? (
        <PhotoEleve
          id={eleve.id}
          nom={nom}
          version={eleve.photo_version}
          className={PLACE}
        />
      ) : (
        <Initiales nom={nom} className={PLACE} />
      )}
      <span className="min-w-0">{nom}</span>
    </span>
  );
}

export const LIGNES_DE_PERSONNES = "max-md:[&_li>div:first-child]:pl-12";
