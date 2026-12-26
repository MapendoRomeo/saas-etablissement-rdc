"use client";

/** Résultats d'une classe : matrice élèves × cours (US-11-05, US-11-06). */

import * as React from "react";
import { useSearchParams } from "next/navigation";
import { ChartNoAxesColumn } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { PastilleMatiere, encreMatiere } from "@/features/assessment/matiere";
import { compter, pourcentage } from "@/features/assessment/outils";
import type {
  CelluleResultat,
  ClasseRef,
  Cours,
  CoursResultats,
  EleveResultats,
  Liste,
  Resultats,
} from "@/features/assessment/types";
// Mêmes arrondis que le bulletin : une note ne change pas d'un écran à l'autre.
import { court, uneDecimale } from "@/features/reportcard/format";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDateHeure, formatDecimal } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { useAnnee, usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

type Periode = {
  id: string;
  name: string;
  status: string;
  parent_period_id: string | null;
};

function Choix({
  libelle,
  valeur,
  options,
  surChangement,
}: {
  libelle: string;
  valeur: string;
  options: { valeur: string; libelle: string }[];
  surChangement: (valeur: string) => void;
}) {
  return (
    <Select value={valeur} onValueChange={surChangement}>
      <SelectTrigger
        aria-label={libelle}
        className="w-auto max-w-full gap-1.5 rounded-full border-transparent bg-survol pr-3.5 pl-4 text-small font-medium hover:border-transparent hover:bg-selection md:h-10"
      >
        <SelectValue placeholder={libelle} />
      </SelectTrigger>
      <SelectContent>
        {options.map((option) => (
          <SelectItem key={option.valeur} value={option.valeur}>
            {option.libelle}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

/** Un échec porte la couleur d'état et le mot, lu et rappelé en légende. */
const SOUS_LE_SEUIL =
  "inline-flex rounded-full bg-danger-fond px-2 py-0.5 font-semibold text-danger";

/** Points d'un élève dans un cours. */
function Cellule({ cellule }: { cellule: CelluleResultat }) {
  const manque =
    cellule.missing_marks > 0 ? (
      <span className="block text-micro font-medium text-alerte">
        {compter(cellule.missing_marks, "manquante")}
      </span>
    ) : null;
  if (cellule.total === null) {
    return (
      <>
        <span className="text-texte-3" aria-label="Sans résultat">
          —
        </span>
        {manque}
      </>
    );
  }
  return (
    <>
      {cellule.passed === false ? (
        <span className={cn(SOUS_LE_SEUIL, "-mr-2")}>
          {uneDecimale(cellule.total)}
          <span className="sr-only"> (sous le seuil)</span>
        </span>
      ) : (
        uneDecimale(cellule.total)
      )}
      {manque}
    </>
  );
}

const EN_TETE =
  "sticky top-0 z-1 border-b border-separateur bg-fond px-3 pt-1 pb-2 text-right align-bottom text-caption font-medium text-texte-2";
const PREMIERE = "sticky left-0 z-1 bg-fond pr-4 text-left";
const LIGNE =
  "border-b border-separateur transition-colors duration-100 group-hover:bg-survol";

/**
 * Combien d'élèves dans chaque tranche ; une colonne par tranche. Au téléphone, une
 * ligne chacune : sept colonnes n'y laissent lire que « Insuf… » et « Satis… ».
 */
function Repartition({
  tranches,
}: {
  tranches: NonNullable<Resultats["stats"]>["distribution"];
}) {
  const plus = Math.max(1, ...tranches.map(({ count }) => count));
  return (
    <ol className="flex h-full gap-2 max-md:flex-col md:min-h-28 md:items-end">
      {tranches.map((tranche) => {
        const bornes = `${formatDecimal(tranche.from)}–${formatDecimal(tranche.to)} %`;
        const part = tranche.count / plus;
        return (
          <li
            key={tranche.from}
            className="min-w-0 items-center max-md:grid max-md:grid-cols-[8.5rem_minmax(0,1fr)_1.5rem] max-md:gap-3 md:flex md:flex-1 md:flex-col md:gap-1"
          >
            <span className="text-small font-semibold tabular max-md:order-last max-md:text-right">
              {tranche.count}
            </span>
            <span
              aria-hidden="true"
              className={cn(
                "origin-bottom animate-pousse rounded-sm max-md:h-3 max-md:w-(--longueur) max-md:min-w-1.5 md:h-(--hauteur) md:w-full md:max-w-12",
                tranche.count > 0 ? "bg-current" : "hachure opacity-45",
              )}
              style={
                {
                  "--hauteur": `${Math.max(6, part * 56)}px`,
                  "--longueur": `${part * 100}%`,
                } as React.CSSProperties
              }
            />
            <span
              className="max-md:order-first max-md:text-caption md:-mx-1 md:w-[calc(100%+0.5rem)] md:truncate md:text-center md:text-micro"
              title={tranche.label ? `${tranche.label}, ${bornes}` : bornes}
            >
              {tranche.label ?? bornes}
              {tranche.label ? (
                <span className="md:hidden">, {bornes}</span>
              ) : null}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

const CASE = "flex min-w-0 flex-col justify-between gap-3 rounded-xl p-5";

/** La moyenne d'abord, puis comment la classe se partage, puis ce qui manque. */
function Synthese({ resultats }: { resultats: Resultats }) {
  const { stats, missing_marks: manquantes } = resultats;
  return (
    <dl className="grid gap-3 md:grid-cols-2 xl:grid-cols-[1.1fr_1.7fr_0.9fr]">
      <div className={cn(CASE, APLATS.lilas)}>
        <dt className="text-small font-semibold">Moyenne de la classe</dt>
        <dd className="flex flex-col gap-0.5">
          <GrandChiffre>{pourcentage(stats?.average ?? null)}</GrandChiffre>
          <span className="text-caption">
            {stats
              ? `de ${pourcentage(stats.min)} à ${pourcentage(stats.max)}, ${compter(resultats.ranked_count ?? 0, "élève classé", "élèves classés")} sur ${resultats.student_count}`
              : resultats.period.name}
          </span>
        </dd>
      </div>
      <div className={cn(CASE, APLATS.menthe, "max-xl:order-last md:max-xl:col-span-2")}>
        <dt className="text-small font-semibold">Répartition des élèves</dt>
        <dd>
          {stats && stats.distribution.length > 0 ? (
            <Repartition tranches={stats.distribution} />
          ) : (
            <span className="text-small">Aucun résultat à répartir.</span>
          )}
        </dd>
      </div>
      <div className={cn(CASE, APLATS.beurre)}>
        <dt className="text-small font-semibold">Notes manquantes</dt>
        <dd className="flex flex-col gap-0.5">
          <GrandChiffre>{String(manquantes)}</GrandChiffre>
          <span className="text-caption">signalées, jamais comptées zéro</span>
        </dd>
      </div>
    </dl>
  );
}

function Matrice({
  resultats,
  surEleve,
}: {
  resultats: Resultats;
  surEleve: (eleve: EleveResultats) => void;
}) {
  const { courses, full_class: complete } = resultats;
  // Classés d'abord, dans l'ordre des places ; sinon par ordre alphabétique.
  const eleves = complete
    ? [...resultats.students].sort(
        (a, b) => (a.rank ?? Infinity) - (b.rank ?? Infinity),
      )
    : resultats.students;
  const maxima = new Map(
    courses.map((cours, index) => [
      cours.class_subject_id,
      resultats.students.find((e) => e.results[index]?.max_total)?.results[
        index
      ]?.max_total ?? null,
    ]),
  );
  const lignesStats: { cle: "average" | "min" | "max"; libelle: string }[] = [
    { cle: "average", libelle: "Moyenne" },
    { cle: "min", libelle: "Plus faible" },
    { cle: "max", libelle: "Plus forte" },
  ];
  return (
    <div className="flex flex-col gap-2">
      <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-caption text-texte-2">
        <span className="inline-flex items-center gap-1.5">
          <span aria-hidden="true" className={cn(SOUS_LE_SEUIL, "tabular")}>
            8,5
          </span>
          échec : sous le seuil du cours
        </span>
        <span>« — » : sans résultat</span>
      </p>
      <div
        role="region"
        aria-label="Résultats de la classe"
        tabIndex={0}
        // La zone défile dans les deux sens : noms et cours restent en vue.
        // `relative` y retient les textes masqués, en position absolue ; sans
        // lui, ils élargissent toute la page.
        className="relative max-h-[80dvh] overflow-auto print:max-h-none"
      >
        <table className="w-full border-separate border-spacing-0 text-small tabular">
          <caption className="sr-only">
            Points de chaque élève par cours, {resultats.class.display_name},{" "}
            {resultats.period.name}
          </caption>
          <thead>
            <tr>
              <th scope="col" className={cn(EN_TETE, PREMIERE, "z-2 pl-0")}>
                Élève
              </th>
              {complete ? (
                <>
                  <th scope="col" className={EN_TETE}>
                    Place
                  </th>
                  <th scope="col" className={EN_TETE}>
                    Total
                  </th>
                </>
              ) : null}
              {courses.map((cours) => (
                <th
                  key={cours.class_subject_id}
                  scope="col"
                  className={cn(EN_TETE, "min-w-26 whitespace-normal")}
                >
                  {/* L'onglet du cahier : la couleur de la matière, en tête. */}
                  <span
                    aria-hidden="true"
                    className={cn(
                      "mb-2 ml-auto block h-2 w-full rounded-full",
                      APLATS[aplatMatiere(cours.subject.name)],
                    )}
                  />
                  <span className="line-clamp-3 text-texte-1">
                    {cours.subject.name}
                    {cours.is_optional ? " (O)" : ""}
                  </span>
                  <span className="block font-normal text-texte-3">
                    {maxima.get(cours.class_subject_id)
                      ? `/ ${formatDecimal(maxima.get(cours.class_subject_id)!)}, `
                      : ""}
                    coef. {formatDecimal(cours.coefficient)}
                  </span>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {eleves.map((eleve) => (
              <tr key={eleve.enrollment_id} className="group">
                <th
                  scope="row"
                  className={cn(
                    PREMIERE,
                    LIGNE,
                    "h-12 font-normal whitespace-nowrap",
                  )}
                >
                  <button
                    type="button"
                    onClick={() => surEleve(eleve)}
                    className="flex min-h-11 items-center gap-3 rounded-full pr-2 text-left font-medium text-texte-1 hover:text-action"
                  >
                    <Initiales nom={eleve.student.display_name} taille="sm" />
                    <span className="max-md:max-w-36 max-md:truncate">
                      {eleve.student.display_name}
                    </span>
                  </button>
                </th>
                {complete ? (
                  <>
                    <td className={cn(LIGNE, "px-3 text-right whitespace-nowrap")}>
                      {eleve.rank ?? (
                        <span className="text-texte-3">
                          {eleve.percentage === null ? "—" : "Non classé"}
                        </span>
                      )}
                    </td>
                    <td
                      className={cn(
                        LIGNE,
                        "px-3 text-right text-body font-semibold whitespace-nowrap",
                      )}
                    >
                      {pourcentage(eleve.percentage)}
                    </td>
                  </>
                ) : null}
                {eleve.results.map((cellule) => (
                  <td
                    key={cellule.class_subject_id}
                    className={cn(LIGNE, "px-3 text-right whitespace-nowrap")}
                  >
                    <Cellule cellule={cellule} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
          <tfoot>
            {lignesStats.map(({ cle, libelle }) => (
              <tr key={cle}>
                <th
                  scope="row"
                  className={cn(
                    PREMIERE,
                    "h-10 bg-structure pl-3 font-normal text-texte-2",
                  )}
                >
                  {libelle}
                </th>
                {complete ? (
                  <>
                    <td className="bg-structure" />
                    <td className="bg-structure px-3 text-right whitespace-nowrap">
                      {pourcentage(resultats.stats?.[cle] ?? null)}
                    </td>
                  </>
                ) : null}
                {courses.map((cours) => (
                  <td
                    key={cours.class_subject_id}
                    className="bg-structure px-3 text-right whitespace-nowrap"
                  >
                    {pourcentage(cours.stats?.[cle] ?? null)}
                  </td>
                ))}
              </tr>
            ))}
          </tfoot>
        </table>
      </div>
    </div>
  );
}

function DetailEleve({
  eleve,
  resultats,
}: {
  eleve: EleveResultats;
  resultats: Resultats;
}) {
  const periodes = new Map(resultats.periods.map((p) => [p.id, p.name]));
  return (
    <div className="flex flex-col gap-6">
      {resultats.full_class ? (
        eleve.percentage === null ? (
          <p className="text-small text-texte-1">
            Aucun résultat publié pour cette période.
          </p>
        ) : (
          <div className={cn(CASE, APLATS.lilas, "gap-1")}>
            <GrandChiffre>{pourcentage(eleve.percentage)}</GrandChiffre>
            <p className="text-small tabular">
              {`${uneDecimale(eleve.weighted_points)} points pondérés sur ${uneDecimale(eleve.weighted_max)} ; place ${eleve.rank} sur ${resultats.ranked_count}`}
            </p>
          </div>
        )
      ) : null}
      {eleve.missing_marks > 0 ? (
        <Alerte
          ton="attention"
          titre={`${compter(eleve.missing_marks, "note manquante", "notes manquantes")}.`}
        >
          Elles ne comptent pas pour zéro : le résultat porte sur les notes
          saisies.
        </Alerte>
      ) : null}
      <ul className="flex flex-col">
        {resultats.courses.map((cours, index) => {
          const cellule = eleve.results[index];
          if (!cellule) return null;
          return (
            <li
              key={cours.class_subject_id}
              className="flex flex-col gap-1 border-b border-separateur py-3 last:border-b-0"
            >
              <div className="flex items-center justify-between gap-3 text-small">
                <span className="flex min-w-0 items-center gap-3 font-medium">
                  <PastilleMatiere nom={cours.subject.name} taille="sm" />
                  <span className="min-w-0 break-words">
                    {cours.subject.name}
                  </span>
                </span>
                <span className="flex shrink-0 flex-col items-end whitespace-nowrap tabular">
                  {cellule.total === null
                    ? "Sans résultat"
                    : `${uneDecimale(cellule.total)} / ${court(cellule.max_total ?? "0")} · ${pourcentage(cellule.percentage)}`}
                  {cellule.passed === false ? (
                    <span className="text-caption font-medium text-danger">
                      Sous le seuil
                    </span>
                  ) : null}
                </span>
              </div>
              {(cellule.categories ?? []).map((detail) => (
                <div
                  key={`${detail.category_id}${detail.period_id}`}
                  className="flex justify-between gap-4 pl-10 text-caption text-texte-2"
                >
                  <span>
                    {detail.name}
                    {detail.period_id && resultats.periods.length > 1
                      ? `, ${periodes.get(detail.period_id) ?? ""}`
                      : ""}
                    {detail.counted || detail.score === null
                      ? ""
                      : " (remplacé)"}
                  </span>
                  <span className="tabular">
                    {detail.score === null
                      ? "—"
                      : `${uneDecimale(detail.score)} / ${court(detail.max_score)}`}
                  </span>
                </div>
              ))}
              {cellule.absences > 0 ? (
                <span className="pl-10 text-caption text-texte-2">
                  {compter(cellule.absences, "absence")} à une évaluation
                </span>
              ) : null}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function repartition(cours: CoursResultats): string {
  if (!cours.stats) return "—";
  return cours.stats.distribution
    .map(
      (tranche) =>
        `${tranche.label ?? `${formatDecimal(tranche.from)}–${formatDecimal(tranche.to)} %`}\u00a0:\u00a0${tranche.count}`,
    )
    .join(" · ");
}

function StatistiquesCours({ cours }: { cours: CoursResultats[] }) {
  return (
    <SectionPage
      titre="Par cours"
      aide="Pourcentages calculés sur les notes publiées."
    >
      <Tableau
        legende="Statistiques par cours"
        lignes={cours}
        cle={(c) => c.class_subject_id}
        colonnes={[
          {
            cle: "cours",
            titre: "Cours",
            rendu: (c) => (
              <span className="flex items-center gap-3 font-medium">
                <PastilleMatiere nom={c.subject.name} taille="sm" />
                <span className="min-w-0 break-words">{c.subject.name}</span>
              </span>
            ),
          },
          {
            cle: "enseignant",
            titre: "Enseignant",
            secondaire: true,
            rendu: (c) =>
              c.teacher?.display_name ?? (
                <span className="text-texte-3">Non affecté</span>
              ),
          },
          {
            cle: "evaluations",
            titre: "Évaluations",
            rendu: (c) =>
              c.warnings.includes("SCHEME_MISSING")
                ? "Aucun barème"
                : c.pending_count > 0
                  ? `${compter(c.published_count, "publiée")}, ${c.pending_count} à publier`
                  : compter(c.published_count, "publiée"),
          },
          {
            cle: "moyenne",
            titre: "Moyenne",
            alignement: "droite",
            mobile: "valeur",
            rendu: (c) => (
              <span className="font-semibold">
                {pourcentage(c.stats?.average ?? null)}
              </span>
            ),
          },
          {
            cle: "reussites",
            titre: "Au-dessus du seuil",
            alignement: "droite",
            mobile: "precision",
            rendu: (c) =>
              c.stats && c.stats.passed !== null ? (
                <span className="flex items-center justify-end gap-3">
                  <span
                    className={cn("hidden w-24 md:block", encreMatiere(c.subject.name))}
                  >
                    <Avancement
                      fait={c.stats.passed}
                      total={c.stats.count}
                      libelle={`${c.stats.passed} élèves sur ${c.stats.count} au-dessus du seuil`}
                      className="h-2"
                    />
                  </span>
                  <span className="md:min-w-17">{`${c.stats.passed} sur ${c.stats.count}`}</span>
                </span>
              ) : (
                "—"
              ),
          },
          {
            cle: "repartition",
            titre: "Répartition",
            secondaire: true,
            mobile: "masquee",
            className: "pl-6",
            rendu: (c) => (
              <span className="text-texte-2">{repartition(c)}</span>
            ),
          },
        ]}
      />
    </SectionPage>
  );
}

function Contenu({ resultats }: { resultats: Resultats }) {
  const [eleve, setEleve] = React.useState<EleveResultats | null>(null);
  const publiees = resultats.courses.reduce(
    (total, cours) => total + cours.published_count,
    0,
  );
  const enAttente = resultats.courses.reduce(
    (total, cours) => total + cours.pending_count,
    0,
  );
  if (resultats.student_count === 0) {
    return (
      <EmptyState
        icon={ChartNoAxesColumn}
        title="Aucun élève n'est inscrit dans cette classe."
      />
    );
  }
  if (publiees === 0 && resultats.computed_at === null) {
    return (
      <EmptyState
        icon={ChartNoAxesColumn}
        title="Aucune note n'est publiée pour cette période."
        description={
          enAttente > 0
            ? `${compter(enAttente, "évaluation attend", "évaluations attendent")} d'être publiée${enAttente > 1 ? "s" : ""}. Les résultats se calculent sur les notes publiées.`
            : "Les résultats se calculent sur les notes publiées."
        }
      />
    );
  }
  return (
    <>
      {resultats.stale ? (
        <Alerte ton="attention" titre="Ces résultats ne sont plus à jour.">
          Un barème, un coefficient ou une inscription a changé depuis le
          dernier calcul.
        </Alerte>
      ) : null}
      {resultats.full_class ? (
        <Synthese resultats={resultats} />
      ) : (
        <p className="text-small text-texte-2">
          Vous voyez les cours que vous enseignez. Le total général et les places
          sont réservés au titulaire et à la direction.
        </p>
      )}
      <Matrice resultats={resultats} surEleve={setEleve} />
      <StatistiquesCours cours={resultats.courses} />
      <Sheet
        open={eleve !== null}
        onOpenChange={(ouvert) => !ouvert && setEleve(null)}
      >
        {eleve ? (
          <SheetContent
            titre={eleve.student.display_name}
            description={`${resultats.class.display_name}, ${resultats.period.name}`}
          >
            <DetailEleve eleve={eleve} resultats={resultats} />
          </SheetContent>
        ) : null}
      </Sheet>
    </>
  );
}

/** Semestre en cours d'abord : période ouverte la plus récente, sinon la première. */
function periodeInitiale(periodes: Periode[]): string {
  const ouvertes = periodes.filter(
    (p) => p.status === "open" && p.parent_period_id !== null,
  );
  return (ouvertes.at(-1) ?? periodes.find((p) => p.status === "open") ?? periodes[0])
    ?.id ?? "";
}

export function EcranResultats() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const recherche = useSearchParams();
  const parametres = { year_id: annee?.id };
  // Les cours suivis disent de quelles classes on voit les notes : un
  // surveillant qui enseigne voit toutes les classes, pas tous les résultats.
  const cours = useLecture<PageApi<Cours>>(
    annee ? "/assessment/courses" : null,
    { parametres: { ...parametres, page_size: 100 } },
  );
  const suivis = cours.data?.items ?? [];
  // Au-delà d'une page de cours, la liste des classes prend le relais.
  const coupee = (cours.data?.total ?? 0) > suivis.length;
  const voitClasses = peut("academic.class.read");
  const toutes = useLecture<Liste<ClasseRef>>(
    annee && coupee && voitClasses ? "/academics/classes" : null,
    { parametres },
  );
  const classes =
    coupee && voitClasses
      ? (toutes.data?.items ?? [])
      : [...new Map(suivis.map((c) => [c.class.id, c.class])).values()];
  const premier = suivis[0];
  // Les périodes de l'année choisie, y compris passée, viennent d'un cours.
  const detail = useLecture<{ periods: Periode[] }>(
    premier ? `/assessment/courses/${premier.class_subject_id}` : null,
  );
  const periodes = detail.data?.periods ?? [];
  // Un paramètre vide dans l'adresse vaut un paramètre absent.
  const classe = recherche.get("class_id") || premier?.class.id || "";
  const periode =
    recherche.get("period_id") || periodeInitiale(periodes);

  const lecture = useLecture<Resultats>(
    classe && periode ? "/assessment/results" : null,
    {
      parametres: { class_id: classe, period_id: periode },
      garderPrecedent: true,
    },
  );
  const calculer = useEcriture<void, Resultats>({
    chemin: "/assessment/results/compute",
    corps: () => ({ class_id: classe, period_id: periode }),
    invalide: ["/assessment/results", "/report-cards"],
    succes: "Résultats calculés.",
  });
  const choisir = (parametre: string, valeur: string) => {
    calculer.reset();
    remplacerParametres({ [parametre]: valeur });
  };
  const resultats = lecture.data;
  const peutCalculer =
    peut("grade.update") &&
    !lectureSeule &&
    resultats?.full_class === true &&
    resultats.student_count > 0 &&
    resultats.period.status !== "locked";
  // Action pleine seulement quand un calcul est attendu.
  const aCalculer = resultats?.stale || resultats?.computed_at === null;
  const aucuneClasse = (
    <EmptyState
      title="Aucune classe à afficher."
      description="Les résultats apparaissent pour les classes où vous enseignez ou que vous dirigez."
    />
  );

  return (
    <CorpsPage>
      <EntetePage
        titre="Résultats"
        precision={resultats?.class.display_name}
        contexte={
          resultats
            ? [
                resultats.period.name,
                resultats.computed_at
                  ? `calculés le ${formatDateHeure(resultats.computed_at)}`
                  : null,
              ]
            : undefined
        }
        actions={
          peutCalculer ? (
            <Button
              variant={aCalculer ? "primary" : "secondary"}
              loading={calculer.isPending}
              loadingText="Calcul…"
              onClick={() => calculer.mutate()}
            >
              {aCalculer ? "Calculer les résultats" : "Recalculer"}
            </Button>
          ) : undefined
        }
      />
      {classes.length > 0 ? (
        <div className="flex flex-wrap items-center gap-2">
          <Choix
            libelle="Classe"
            valeur={classe}
            options={classes.map((c) => ({
              valeur: c.id,
              libelle: c.display_name,
            }))}
            surChangement={(valeur) => choisir("class_id", valeur)}
          />
          <Choix
            libelle="Période"
            valeur={periode}
            options={periodes.map((p) => ({
              valeur: p.id,
              libelle: p.name,
            }))}
            surChangement={(valeur) => choisir("period_id", valeur)}
          />
          {coupee && !voitClasses ? (
            <p className="text-small text-texte-2">
              Classes de vos {suivis.length} premiers cours sur{" "}
              {cours.data?.total}. Pour les voir toutes, demandez l&apos;accès
              aux classes.
            </p>
          ) : null}
        </div>
      ) : null}
      {calculer.error ? (
        <AlerteErreur
          titre={calculer.error.message}
          details={calculer.error.details}
          requestId={calculer.error.requestId}
        />
      ) : null}
      <EtatLecture
        lecture={cours}
        titreErreur="Les classes n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={aucuneClasse}
      >
        {() => (
          <EtatLecture<unknown>
            lecture={coupee && voitClasses ? toutes : cours}
            titreErreur="Les classes n'ont pas pu être chargées."
            estVide={() => classes.length === 0}
            vide={aucuneClasse}
          >
            {() => (
              <EtatLecture
                lecture={lecture}
                titreErreur="Les résultats n'ont pas pu être chargés."
                chargement={<SkeletonTable rows={10} columns={8} />}
              >
                {(donnees) => <Contenu resultats={donnees} />}
              </EtatLecture>
            )}
          </EtatLecture>
        )}
      </EtatLecture>
    </CorpsPage>
  );
}
