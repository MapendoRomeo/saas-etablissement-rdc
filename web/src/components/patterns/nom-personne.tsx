import { cn } from "@/lib/utils";

export type NomDePersonne = {
  last_name: string;
  middle_name?: string | null;
  first_name: string;
};

/**
 * Nom d'une personne dans une liste (direction artistique § 8.1) : « NOM
 * POST-NOM » accentué, prénom en maigre. L'œil suit la clé de tri, et deux
 * homonymes se distinguent par le prénom.
 */
export function NomPersonne({
  personne,
  className,
}: {
  personne: NomDePersonne;
  className?: string;
}) {
  return (
    <span className={cn("font-normal", className)}>
      <span className="font-semibold">
        {[personne.last_name, personne.middle_name].filter(Boolean).join(" ")}
      </span>{" "}
      {personne.first_name}
    </span>
  );
}
