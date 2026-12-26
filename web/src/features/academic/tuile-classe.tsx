import Link from "next/link";
import { ArrowUpRight, TriangleAlert, UserRound } from "lucide-react";
import { APLATS } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { aplatAnnee } from "@/features/academic/couleurs";
import {
  STATUTS_CLASSE,
  compter,
  type Classe,
} from "@/features/academic/types";
import { cn } from "@/lib/utils";

/** « 12 places libres », « Complète », « 4 élèves de trop ». */
export function places(classe: Classe): string {
  if (classe.capacity === null) return "Capacité non fixée";
  const libres = classe.capacity - classe.student_count;
  if (libres === 0) return "Complète";
  return libres > 0
    ? compter(libres, "place libre", "places libres")
    : compter(-libres, "élève de trop", "élèves de trop");
}

/** Élèves face aux places : le pris est plein, le libre est hachuré. */
export function JaugeClasse({
  classe,
  className,
}: {
  classe: Classe;
  className?: string;
}) {
  // Sans capacité, la place reste : les tuiles d'une rangée s'alignent.
  if (classe.capacity === null) return <div className={cn("h-3", className)} />;
  return (
    <Avancement
      fait={classe.student_count}
      total={classe.capacity}
      libelle={`${compter(classe.student_count, "élève")} pour ${compter(classe.capacity, "place")}`}
      className={className}
    />
  );
}

/**
 * Une classe sur l'aplat de son année d'études : son effectif face aux places,
 * puis son titulaire. Toute la tuile mène à la fiche.
 */
export function TuileClasse({ classe }: { classe: Classe }) {
  const { student_count: inscrits, capacity, homeroom_teacher } = classe;
  const depasse = capacity !== null && inscrits > capacity;
  // « 1re primaire A » dit déjà son année ; « 3e Scientifique A » non.
  const grade = classe.display_name.startsWith(classe.grade.name)
    ? null
    : classe.grade.name;
  const statut =
    classe.status === "active" ? null : STATUTS_CLASSE[classe.status];
  return (
    <li
      className={cn(
        "group/classe relative flex min-w-0 flex-col gap-5 rounded-xl p-5 transition-transform duration-200 ease-out hover:-translate-y-0.5 active:translate-y-0",
        APLATS[aplatAnnee(classe.grade.name)],
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-0.5">
          <h3 className="text-headline font-semibold break-words">
            <Link
              href={`/scolarite/classes/${classe.id}`}
              className="after:absolute after:inset-0 after:rounded-xl"
            >
              {classe.display_name}
            </Link>
          </h3>
          {grade || statut ? (
            <p className="text-caption">
              {[grade, statut].filter(Boolean).join(" · ")}
            </p>
          ) : null}
        </div>
        <span
          aria-hidden="true"
          className="-mt-1.5 -mr-1.5 inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1 transition-transform duration-200 ease-out group-hover/classe:rotate-45"
        >
          <ArrowUpRight strokeWidth={1.9} className="size-4.5" />
        </span>
      </div>
      <div className="mt-auto flex flex-col gap-2">
        <div className="flex flex-wrap items-baseline justify-between gap-x-3">
          <GrandChiffre>{compter(inscrits, "élève")}</GrandChiffre>
          <span className="inline-flex items-center gap-1 text-caption">
            {depasse ? (
              <TriangleAlert
                aria-label="Capacité dépassée"
                className="size-4 shrink-0"
              />
            ) : null}
            {places(classe)}
          </span>
        </div>
        <JaugeClasse classe={classe} />
      </div>
      <p className="flex min-w-0 items-center gap-2 text-small">
        {homeroom_teacher ? (
          <>
            <Initiales
              nom={homeroom_teacher.display_name}
              taille="sm"
              className="bg-fond text-texte-1"
            />
            <span className="min-w-0 truncate">
              {homeroom_teacher.display_name}
            </span>
          </>
        ) : (
          <>
            <span
              aria-hidden="true"
              className="relative inline-flex size-7 shrink-0 items-center justify-center overflow-hidden rounded-full"
            >
              <span className="hachure absolute inset-0 opacity-30" />
              <UserRound strokeWidth={1.9} className="relative size-4" />
            </span>
            Sans titulaire
          </>
        )}
      </p>
    </li>
  );
}
