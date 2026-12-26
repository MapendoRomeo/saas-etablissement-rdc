import Link from "next/link";
import { ChevronRight, CircleAlert, TriangleAlert } from "lucide-react";
import {
  APLATS,
  aplatMatiere,
  type Aplat,
} from "@/components/patterns/aplats";
import { cn } from "@/lib/utils";
import type { CoursPlanifie } from "./types";

/** Ce que la case précise : tout sauf la ressource dont c'est l'agenda. */
export type AngleVue = "classe" | "enseignant" | "salle";

export type SignalCase = "bloquant" | "signale" | null;

export function lignesDuCours(
  cours: CoursPlanifie,
  angle: AngleVue,
): { titre: string; details: string[] } {
  const garder = (textes: (string | undefined)[]) =>
    textes.filter((texte): texte is string => Boolean(texte));
  const { subject, teacher, room } = cours;
  switch (angle) {
    case "classe":
      return {
        titre: subject.name,
        details: garder([teacher.display_name, room?.name]),
      };
    case "enseignant":
      return {
        titre: cours.class.display_name,
        details: garder([
          subject.name,
          room?.name,
          // Ailleurs, le nom de l'enseignant porte déjà « (remplacement) ».
          cours.replaces
            ? `Remplace ${cours.replaces.display_name}`
            : undefined,
        ]),
      };
    case "salle":
      return {
        titre: cours.class.display_name,
        details: garder([subject.name, teacher.display_name]),
      };
  }
}

/** Le signal d'une case, dit comme il est écrit. */
const SIGNAUX = { bloquant: "conflit", signale: "autre brouillon" } as const;

export function resumeDuCours(
  cours: CoursPlanifie | undefined,
  angle: AngleVue,
  signal: SignalCase = null,
): string {
  if (!cours) return "libre";
  const { titre, details } = lignesDuCours(cours, angle);
  return [titre, ...details, ...(signal ? [SIGNAUX[signal]] : [])].join(", ");
}

/**
 * Séance dans la grille : un aplat plein à la couleur de sa matière, comme son
 * protège-cahier. Un conflit garde sa propre couleur, avec un mot et une icône.
 */
export function BlocSeance({
  titre,
  details = [],
  aplat = "brume",
  signal = null,
  children,
}: {
  titre: string;
  details?: readonly string[];
  /** Couleur de la matière ; neutre pour une simple heure de cours. */
  aplat?: Aplat;
  signal?: SignalCase;
  /** Sous les détails : ce que le bloc permet de faire. */
  children?: React.ReactNode;
}) {
  return (
    <span
      className={cn(
        "flex h-full min-h-18 w-full flex-col gap-0.5 rounded-md px-3 py-2.5 text-left md:max-lg:px-2 print:min-h-0 print:border print:border-separateur print:py-1",
        APLATS[aplat],
        signal === "bloquant" && "inset-ring-2 inset-ring-danger",
        signal === "signale" && "inset-ring-2 inset-ring-alerte",
      )}
    >
      <span className="text-body leading-snug font-semibold break-words hyphens-auto md:text-small md:leading-snug md:max-lg:text-caption print:text-caption">
        {titre}
      </span>
      {details.map((detail) => (
        <span
          key={detail}
          className="text-small break-words md:text-micro print:text-micro"
        >
          {detail}
        </span>
      ))}
      {signal ? (
        <span
          className={cn(
            "sans-impression mt-1 inline-flex items-center gap-1 self-start rounded-full bg-fond px-2 py-0.5 text-micro font-semibold",
            signal === "bloquant" ? "text-danger" : "text-alerte",
          )}
        >
          {signal === "bloquant" ? (
            <CircleAlert aria-hidden="true" className="size-3.5 shrink-0" />
          ) : (
            <TriangleAlert aria-hidden="true" className="size-3.5 shrink-0" />
          )}
          {signal === "bloquant" ? "Conflit" : "Autre brouillon"}
        </span>
      ) : null}
      {children}
    </span>
  );
}

/** Garde « Salle 4 » ou « gestion A » d'un seul tenant dans une colonne étroite. */
function insecable(texte: string): string {
  return texte.replace(/ (\S{1,3})$/, "\u00a0$1");
}

export function CoursAffiche({
  cours,
  angle,
  signal,
  lienAppel,
}: {
  cours: CoursPlanifie;
  angle: AngleVue;
  signal?: SignalCase;
  /** Le cours a lieu aujourd'hui : tout le bloc mène à son appel. */
  lienAppel?: string;
}) {
  const { titre, details } = lignesDuCours(cours, angle);
  const bloc = (
    <BlocSeance
      titre={insecable(titre)}
      details={details.map(insecable)}
      // La matière garde sa couleur, même quand la classe est en titre.
      aplat={aplatMatiere(cours.subject.name)}
      signal={signal}
    >
      {lienAppel ? (
        <span className="sans-impression mt-auto inline-flex items-center gap-0.5 pt-1 text-micro font-semibold">
          Appel
          <ChevronRight aria-hidden="true" className="size-3.5" />
        </span>
      ) : null}
    </BlocSeance>
  );
  return lienAppel ? (
    <Link
      href={lienAppel}
      className="block h-full rounded-md transition-[filter] duration-150 hover:brightness-95"
    >
      {bloc}
    </Link>
  ) : (
    bloc
  );
}
