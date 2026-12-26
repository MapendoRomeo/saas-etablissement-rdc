"use client";

/**
 * Semaine posée sur le papier d'un cahier : heures à gauche, jours en colonnes,
 * un aplat par cours. Le jour et l'heure en cours sont à l'encre ; à leur
 * croisement, le cours du moment est cerné. Sous 768 px, une journée à la fois,
 * en frise. En modification, chaque case est un bouton : flèches pour se
 * déplacer, Entrée pour ouvrir, un seul arrêt de tabulation.
 */

import * as React from "react";
import { Plus } from "lucide-react";
import { BandeJours } from "@/components/patterns/bande-jours";
import { cn } from "@/lib/utils";
import { useMaintenant } from "./maintenant";
import {
  JOURS,
  caseVoisine,
  construireGrille,
  enMinutes,
  formatPlage,
  nomJour,
  plageEnCours,
  type Grille,
  type Instant,
  type Plage,
  type PositionCase,
} from "./semaine";
import type { Creneau } from "./types";

export type GrilleSemaineProps = {
  /** Décrit la grille, ex. « Emploi du temps de 1re Électronique A ». */
  legende: string;
  creneaux: readonly Creneau[];
  /** Contenu d'une case ; `null` si elle est libre. */
  contenu: (creneau: Creneau) => React.ReactNode;
  /** Résumé lu avec la case, ex. « Mathématiques, Kalala Grâce ». */
  description: (creneau: Creneau) => string;
  /** Rend les cases actionnables. */
  surOuverture?: (creneau: Creneau) => void;
  /** Suppr ou Retour arrière sur une case occupée. */
  surRetrait?: (creneau: Creneau) => void;
};

/** Première case retenue dans la vue affichée : semaine, ou jour au téléphone. */
function trouverCase(
  retenue: (element: HTMLElement) => boolean,
): HTMLElement | undefined {
  const cases = [
    ...document.querySelectorAll<HTMLElement>("[data-creneau]"),
  ].filter(retenue);
  return cases.find((c) => c.offsetParent !== null) ?? cases[0];
}

/** Donne le focus à la case d'un créneau, dans la vue affichée. */
export function focaliserCase(creneau: string): void {
  const visible = trouverCase(({ dataset }) => dataset.creneau === creneau);
  visible?.scrollIntoView({ block: "center" });
  visible?.focus();
}

/** Donne le focus à la grille, sur sa case d'arrêt. */
export function focaliserGrille(): void {
  trouverCase(({ tabIndex }) => tabIndex === 0)?.focus();
}

/** Début et fin l'un sous l'autre ; à l'encre pendant cette heure. */
function Heures({
  plage,
  libelle,
  enCours = false,
}: {
  plage: Plage;
  libelle?: string | null;
  enCours?: boolean;
}) {
  return (
    <span
      className={cn(
        "inline-block rounded-md px-2 py-1.5 tabular",
        enCours && "bg-encre text-sur-encre print:bg-fond print:text-texte-1",
      )}
    >
      {libelle ? <span className="sr-only">{libelle}, </span> : null}
      <span className="block text-small font-semibold">{plage.debut}</span>
      <span className="sr-only"> à </span>
      <span
        className={cn("block text-micro", enCours ? "opacity-80" : "text-texte-3")}
      >
        {plage.fin}
      </span>
    </span>
  );
}

const estEnCours = (creneau: Creneau, { jour, minutes }: Instant) =>
  creneau.day_of_week === jour &&
  plageEnCours({ debut: creneau.start_time, fin: creneau.end_time }, minutes);

/** Cerne le cours du moment, sans rien déplacer autour. */
const CERNE =
  "rounded-md outline-2 outline-offset-2 outline-encre print:outline-none";

type PropsCase = Pick<
  GrilleSemaineProps,
  "contenu" | "description" | "surRetrait"
> & {
  creneau: Creneau;
  surOuverture: (creneau: Creneau) => void;
  enCours: boolean;
} & Omit<React.ComponentProps<"button">, "children" | "onClick">;

function CaseBouton({
  creneau,
  contenu,
  description,
  surOuverture,
  surRetrait,
  enCours,
  onKeyDown,
  className,
  ...props
}: PropsCase) {
  const rendu = contenu(creneau);
  const plage = formatPlage(creneau.start_time, creneau.end_time);
  return (
    <button
      type="button"
      data-creneau={creneau.id}
      aria-label={`${nomJour(creneau.day_of_week)}, ${plage} : ${description(creneau)}`}
      onClick={() => surOuverture(creneau)}
      onKeyDown={(evenement) => {
        onKeyDown?.(evenement);
        const { key } = evenement;
        if (surRetrait && rendu !== null && (key === "Delete" || key === "Backspace")) {
          evenement.preventDefault();
          surRetrait(creneau);
        }
      }}
      className={cn(
        "group/case flex min-h-18 w-full items-stretch rounded-md transition-[filter,background-color] duration-150",
        rendu === null
          ? "items-center justify-center hover:bg-selection"
          : "hover:brightness-95",
        // Le cerne laisse la place au focus du clavier, plus visible.
        enCours &&
          "not-focus-visible:outline-2 not-focus-visible:outline-offset-2 not-focus-visible:outline-encre",
        className,
      )}
      {...props}
    >
      {rendu ?? (
        <span
          aria-hidden="true"
          className="flex size-7 items-center justify-center rounded-full bg-fond text-texte-3 group-hover/case:bg-bouton group-hover/case:text-sur-bouton"
        >
          <Plus strokeWidth={2} className="size-4" />
        </span>
      )}
    </button>
  );
}

function premiereCase(grille: Grille): PositionCase {
  for (const [ligne, rangee] of grille.lignes.entries()) {
    if (rangee.genre !== "plage") continue;
    const colonne = rangee.creneaux.findIndex(Boolean);
    if (colonne >= 0) return { ligne, colonne };
  }
  return { ligne: 0, colonne: 0 };
}

function caseExiste(grille: Grille, { ligne, colonne }: PositionCase): boolean {
  const rangee = grille.lignes[ligne];
  return rangee?.genre === "plage" && Boolean(rangee.creneaux[colonne]);
}

function TableauSemaine({
  legende,
  grille,
  contenu,
  description,
  surOuverture,
  surRetrait,
}: Omit<GrilleSemaineProps, "creneaux"> & { grille: Grille }) {
  const [active, setActive] = React.useState<PositionCase | null>(null);
  // La grille a pu changer depuis : autre classe, autre horaire.
  const arret =
    active && caseExiste(grille, active) ? active : premiereCase(grille);
  const maintenant = useMaintenant();
  const jourDeClasse = grille.jours.includes(maintenant.jour);
  const heureActuelle = (plage: Plage) =>
    jourDeClasse && plageEnCours(plage, maintenant.minutes);

  function deplacer(
    evenement: React.KeyboardEvent<HTMLButtonElement>,
    depuis: PositionCase,
  ) {
    const cible = caseVoisine(grille, depuis, evenement.key);
    if (!cible) return;
    evenement.preventDefault();
    setActive(cible);
    evenement.currentTarget
      .closest("table")
      ?.querySelector<HTMLElement>(
        `[data-position="${cible.ligne}-${cible.colonne}"]`,
      )
      ?.focus();
  }

  return (
    <div className="relative hidden md:block print:block">
      {/* Le papier du cahier : les cases vides le laissent voir. */}
      <div
        aria-hidden="true"
        className="seyes absolute top-12 right-0 bottom-0 left-17 rounded-lg print:hidden"
      />
      <table
        role={surOuverture ? "grid" : undefined}
        className="relative w-full table-fixed border-separate border-spacing-0"
      >
        <caption className="sr-only">{legende}</caption>
        <colgroup>
          <col className="w-17" />
          {grille.jours.map((jour) => (
            <col key={jour} />
          ))}
        </colgroup>
        <thead>
          <tr>
            <th scope="col" className="h-12">
              <span className="sr-only">Heure</span>
            </th>
            {grille.jours.map((jour) => (
              <th
                key={jour}
                scope="col"
                className="h-12 px-1 pb-2 text-left align-bottom text-small font-semibold text-texte-2"
              >
                <span
                  className={cn(
                    "inline-flex h-8 max-w-full items-center rounded-full px-3 md:max-lg:px-2",
                    jour === maintenant.jour &&
                      "bg-encre text-sur-encre print:bg-fond print:px-0 print:text-texte-2",
                  )}
                >
                  <span className="truncate">{nomJour(jour)}</span>
                  {jour === maintenant.jour ? (
                    <span className="sr-only"> (aujourd&apos;hui)</span>
                  ) : null}
                </span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {grille.lignes.map((rangee, ligne) =>
            rangee.genre === "pause" ? (
              <tr key={rangee.cle}>
                <th
                  scope="row"
                  colSpan={grille.jours.length + 1}
                  // Une bande blanche coupe la page : personne n'a cours.
                  className="bg-fond px-2 py-1.5 text-left text-micro font-medium text-texte-3 tabular"
                >
                  <span
                    className={cn(
                      heureActuelle(rangee.plage) &&
                        "-mx-2 rounded-full bg-encre px-2 py-1 text-sur-encre print:bg-fond print:text-texte-2",
                    )}
                  >
                    {formatPlage(rangee.plage.debut, rangee.plage.fin)} · pause
                  </span>
                </th>
              </tr>
            ) : (
              <tr key={rangee.cle} className="print:break-inside-avoid">
                <th scope="row" className="py-1 text-left align-top font-normal">
                  <Heures
                    plage={rangee.plage}
                    libelle={rangee.libelle}
                    enCours={heureActuelle(rangee.plage)}
                  />
                </th>
                {rangee.creneaux.map((creneau, colonne) => {
                  if (!creneau) {
                    return (
                      // Aucune heure de cours ce jour-là : la page s'arrête.
                      <td key={grille.jours[colonne]} className="bg-fond">
                        <span className="sr-only">Pas de cours à cette heure</span>
                      </td>
                    );
                  }
                  const seul =
                    arret.ligne === ligne && arret.colonne === colonne;
                  const enCours = estEnCours(creneau, maintenant);
                  const rendu = surOuverture ? null : contenu(creneau);
                  return (
                    <td
                      key={creneau.id}
                      // `h-px` laisse la case occuper toute la hauteur de ligne.
                      className="h-px p-1 align-top"
                    >
                      {surOuverture ? (
                        <CaseBouton
                          creneau={creneau}
                          contenu={contenu}
                          description={description}
                          surOuverture={surOuverture}
                          surRetrait={surRetrait}
                          enCours={enCours}
                          data-position={`${ligne}-${colonne}`}
                          tabIndex={seul ? 0 : -1}
                          onFocus={() => setActive({ ligne, colonne })}
                          onKeyDown={(e) => deplacer(e, { ligne, colonne })}
                          className="h-full"
                        />
                      ) : (
                        <div className={cn("h-full", enCours && CERNE)}>
                          {rendu ?? <span className="sr-only">Libre</span>}
                          {enCours ? (
                            <span className="sr-only"> En ce moment</span>
                          ) : null}
                        </div>
                      )}
                    </td>
                  );
                })}
              </tr>
            ),
          )}
        </tbody>
      </table>
    </div>
  );
}

function VueJour({
  legende,
  grille,
  creneaux,
  contenu,
  description,
  surOuverture,
  surRetrait,
}: GrilleSemaineProps & { grille: Grille }) {
  const [choisi, setChoisi] = React.useState<number | null>(null);
  const maintenant = useMaintenant();
  const jour =
    [choisi, maintenant.jour].find(
      (j) => j !== null && grille.jours.includes(j),
    ) ??
    grille.jours[0] ??
    1;
  const duJour = creneaux
    .filter((creneau) => creneau.day_of_week === jour)
    .toSorted((a, b) => a.start_time.localeCompare(b.start_time));
  return (
    <div className="flex flex-col gap-4 md:hidden print:hidden">
      <BandeJours
        libelle="Jour"
        jours={grille.jours.map((numero) => ({
          cle: String(numero),
          libelle: nomJour(numero),
          court: JOURS[numero - 1]?.court ?? "",
          // Un point sous le jour d'aujourd'hui, pour y revenir.
          marque: numero === maintenant.jour,
        }))}
        valeur={String(jour)}
        surChangement={(valeur) => setChoisi(Number(valeur))}
      />
      <ul
        key={jour}
        aria-label={`${legende}, ${nomJour(jour)}`}
        className="flex animate-page flex-col"
      >
        {duJour.map((creneau, rang) => {
          const enCours = estEnCours(creneau, maintenant);
          const fin = duJour[rang - 1]?.end_time;
          const pause = fin ? enMinutes(creneau.start_time) - enMinutes(fin) : 0;
          return (
            <li
              key={creneau.id}
              className="grid grid-cols-[3.5rem_0.75rem_minmax(0,1fr)] gap-x-2"
            >
              {pause > 0 ? (
                <p className="relative col-start-2 col-end-4 py-2 pl-5 text-caption text-texte-3 before:absolute before:inset-y-0 before:left-1.5 before:border-l before:border-dashed before:border-bordure-champ">
                  Pause de {pause} min
                </p>
              ) : null}
              <span className="col-start-1 py-1">
                <Heures
                  plage={{ debut: creneau.start_time, fin: creneau.end_time }}
                  libelle={creneau.label}
                  enCours={enCours}
                />
              </span>
              {/* La frise : un trait continu, un point au début de chaque heure. */}
              <span
                aria-hidden="true"
                className="relative before:absolute before:inset-y-0 before:left-1.5 before:border-l before:border-separateur"
              >
                <span
                  className={cn(
                    "absolute top-3.5 left-0.5 size-2 rounded-full ring-2 ring-fond",
                    enCours ? "bg-encre" : "bg-bordure-champ",
                  )}
                />
              </span>
              <div className="py-1">
                {surOuverture ? (
                  <CaseBouton
                    creneau={creneau}
                    contenu={contenu}
                    description={description}
                    surOuverture={surOuverture}
                    surRetrait={surRetrait}
                    enCours={enCours}
                    className={contenu(creneau) === null ? "seyes" : undefined}
                  />
                ) : (
                  <div className={cn(enCours && CERNE)}>
                    {contenu(creneau) ?? (
                      <span className="seyes flex min-h-14 items-center rounded-md px-3">
                        <span className="rounded-full bg-fond px-2 text-small text-texte-3">
                          Libre
                        </span>
                      </span>
                    )}
                  </div>
                )}
              </div>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function GrilleSemaine(props: GrilleSemaineProps) {
  const { creneaux, ...reste } = props;
  const grille = React.useMemo(() => construireGrille(creneaux), [creneaux]);
  return (
    <>
      <TableauSemaine grille={grille} {...reste} />
      <VueJour grille={grille} {...props} />
    </>
  );
}
