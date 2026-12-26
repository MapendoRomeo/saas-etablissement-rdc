/**
 * Parcours d'un cycle : préparé, calculé, approuvé, versé, clôturé. Le fait est plein, le
 * reste est hachuré, et chaque étape faite dit par qui et quand. Prend la
 * couleur du texte de l'aplat qui le porte.
 */

import { Initiales } from "@/components/patterns/initiales";
import { salaires } from "@/features/paie/affichage";
import type { Cycle } from "@/features/paie/types";
import { formatDate, formatDateHeure } from "@/lib/format";
import { cn } from "@/lib/utils";

type Jalon = {
  cle: string;
  libelle: string;
  fait: boolean;
  auteur?: string;
  precision?: string;
};

export function jalonsDuCycle(cycle: Cycle): Jalon[] {
  const calcule = cycle.status !== "draft";
  const approuve = cycle.approved_at !== null;
  const verse = cycle.paid_at !== null;
  const restent = cycle.unpaid.reduce(
    (nombre, { employee_count }) => nombre + employee_count,
    0,
  );
  if (cycle.reverses_run_id) {
    return [
      {
        cle: "demande",
        libelle: "Annulation demandée",
        fait: true,
        auteur: cycle.created_by.label,
        precision: formatDateHeure(cycle.created_at),
      },
      {
        cle: "approuve",
        libelle: approuve ? "Annulation approuvée" : "À approuver",
        fait: approuve,
        auteur: cycle.approved_by?.label,
        precision: cycle.approved_at
          ? formatDateHeure(cycle.approved_at)
          : "par une autre personne",
      },
    ];
  }
  return [
    {
      cle: "prepare",
      libelle: "Préparé",
      fait: true,
      auteur: cycle.created_by.label,
      precision: formatDateHeure(cycle.created_at),
    },
    {
      cle: "calcule",
      libelle: calcule ? "Calculé" : "À calculer",
      fait: calcule,
      precision:
        calcule && cycle.calculated_at
          ? formatDateHeure(cycle.calculated_at)
          : undefined,
    },
    {
      cle: "approuve",
      libelle: approuve ? "Approuvé" : "À approuver",
      fait: approuve,
      auteur: cycle.approved_by?.label,
      precision: cycle.approved_at
        ? formatDateHeure(cycle.approved_at)
        : "par une deuxième personne",
    },
    {
      cle: "verse",
      libelle:
        restent > 0 ? "Versement incomplet" : verse ? "Versé" : "À verser",
      fait: verse && restent === 0,
      auteur: restent > 0 ? undefined : cycle.paid_by?.label,
      precision:
        restent > 0
          ? `${salaires(restent)} à verser de nouveau`
          : cycle.paid_at
            ? formatDateHeure(cycle.paid_at)
            : cycle.payment_date
              ? `prévu le ${formatDate(cycle.payment_date)}`
              : "par une troisième personne",
    },
    {
      cle: "cloture",
      libelle: cycle.closed_at ? "Clôturé" : "À clôturer",
      fait: cycle.closed_at !== null,
      auteur: cycle.closed_by?.label,
      precision: cycle.closed_at
        ? formatDateHeure(cycle.closed_at)
        : "plus aucun versement ensuite",
    },
  ];
}

export function ParcoursCycle({
  cycle,
  resume = false,
  className,
}: {
  cycle: Cycle;
  /** Sans les noms ni les dates, pour une tuile qui mène au cycle. */
  resume?: boolean;
  className?: string;
}) {
  const jalons = jalonsDuCycle(cycle);
  const suivant = jalons.find(({ fait }) => !fait)?.cle;
  return (
    <nav aria-label="Avancement du cycle" className={className}>
      <ol
        className={cn(
          "grid gap-1.5",
          resume
            ? "grid-cols-5"
            : jalons.length === 2
              ? "gap-y-4 md:grid-cols-2"
              : "gap-y-4 md:grid-cols-3 lg:grid-cols-5",
        )}
      >
        {jalons.map(({ cle, libelle, fait, auteur, precision }, rang) => {
          const prochain = cle === suivant;
          return (
            <li
              key={cle}
              aria-current={prochain ? "step" : undefined}
              className={cn(
                "flex min-w-0 gap-3",
                resume ? "flex-col gap-2" : "md:flex-col",
              )}
            >
              <span
                aria-hidden="true"
                // Les étapes faites se remplissent l'une après l'autre.
                style={{ animationDelay: `${rang * 90}ms` }}
                className={cn(
                  "shrink-0 rounded-full",
                  resume ? "h-3 w-full" : "w-3 md:h-3 md:w-full",
                  fait
                    ? "origin-left bg-current md:animate-avance"
                    : "hachure opacity-45",
                )}
              />
              <div className="flex min-w-0 flex-col gap-2 pr-3">
                <p
                  className={cn(
                    "font-semibold",
                    resume
                      ? "text-caption max-md:sr-only"
                      : "flex flex-wrap items-center gap-x-2 gap-y-1 text-headline",
                  )}
                >
                  {libelle}
                  {prochain && !resume ? (
                    <span className="rounded-full bg-fond px-2.5 py-0.5 text-micro text-texte-1">
                      Prochaine étape
                    </span>
                  ) : null}
                </p>
                {resume || !(auteur || precision) ? null : (
                  <div className="flex min-w-0 items-center gap-2.5 text-small">
                    {auteur ? (
                      <Initiales nom={auteur} className="bg-fond text-texte-1" />
                    ) : null}
                    <div className="flex min-w-0 flex-col">
                      {auteur ? (
                        <span className="font-medium break-words">{auteur}</span>
                      ) : null}
                      <span className={auteur ? "text-caption" : undefined}>
                        {precision}
                      </span>
                    </div>
                  </div>
                )}
              </div>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
