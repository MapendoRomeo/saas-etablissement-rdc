"use client";

/**
 * Aperçu du bulletin, composé depuis son contenu figé : mêmes rubriques, mêmes
 * colonnes et mêmes arrondis que le PDF. La feuille reste blanche en mode
 * sombre : c'est l'image d'un document imprimé.
 */

import * as React from "react";
import { formatDate } from "@/lib/format";
import { cn } from "@/lib/utils";
import {
  TIRET,
  absences,
  court,
  intitule,
  ordinal,
  pourcentage,
  uneDecimale,
} from "./format";
import type {
  BlocNotes,
  CaseNote,
  Instantane,
  StatutBulletin,
  Total,
} from "./types";

const FILIGRANES: Partial<Record<StatutBulletin, string>> = {
  draft: "BROUILLON",
  generated: "BROUILLON",
  reviewed: "BROUILLON",
  amended: "REMPLACÉ",
};

/** Les mots du PDF (`RegleAnnuelle::libelle`) : une école en trimestres lit « trimestriels ». */
function regleMoyenne(parties: number): string {
  if (parties === 2) return "moyenne des pourcentages semestriels";
  if (parties === 3) return "moyenne des pourcentages trimestriels";
  return "moyenne des pourcentages de chaque partie de l'année";
}

function joindre(parties: (string | null | undefined)[]): string {
  return parties.filter(Boolean).join(" · ");
}

function Champ({
  libelle,
  valeur,
}: {
  libelle: string;
  valeur: React.ReactNode;
}) {
  return (
    <div className="flex gap-2">
      <dt className="w-24 shrink-0 text-texte-2">{libelle}</dt>
      <dd className="min-w-0 font-semibold break-words">{valeur || TIRET}</dd>
    </div>
  );
}

/** Maximum commun à une colonne, écrit une fois dans son titre. */
function maximumCommun(bloc: BlocNotes, rang: number): string | null {
  const maxima = new Set(
    bloc.subjects.flatMap((cours) => cours.cells[rang]?.max ?? []),
  );
  return maxima.size === 1 ? [...maxima][0]! : null;
}

function Note({ note, maximum }: { note: CaseNote | null; maximum: string | null }) {
  if (!note?.score) {
    return (
      <>
        <span aria-hidden="true">{TIRET}</span>
        <span className="sr-only">Aucune note</span>
      </>
    );
  }
  const texte = maximum
    ? uneDecimale(note.score)
    : `${uneDecimale(note.score)}/${court(note.max)}`;
  // Examen remplacé par le repêchage : lisible, mais non compté.
  return note.counted ? texte : <span className="text-texte-3">{texte}</span>;
}

const CELLULE = "border border-separateur px-1.5 py-1";

function TableauNotes({ bloc, titre }: { bloc: BlocNotes; titre: boolean }) {
  const maxima = bloc.columns.map((_, rang) => maximumCommun(bloc, rang));
  return (
    <div className="flex flex-col gap-1">
      {titre ? <h3 className="font-semibold">{bloc.period.name}</h3> : null}
      {/* Sur un téléphone, le tableau défile dans la feuille, pas la page. */}
      <div className="relative overflow-x-auto" tabIndex={0} role="group" aria-label={`Notes, ${bloc.period.name}`}>
        <table className="w-full min-w-160 border-collapse tabular">
          <caption className="sr-only">Notes, {bloc.period.name}</caption>
          <thead>
            <tr className="bg-structure text-right align-middle">
              <th scope="col" className={cn(CELLULE, "text-left")}>
                Cours
              </th>
              <th scope="col" className={CELLULE}>
                Max
              </th>
              {bloc.columns.map((colonne, rang) => (
                <th
                  key={`${colonne.category_id}-${colonne.period_id}`}
                  scope="col"
                  title={colonne.category}
                  className={CELLULE}
                >
                  {colonne.label}
                  {maxima[rang] ? (
                    <span className="block font-normal">
                      /{court(maxima[rang])}
                    </span>
                  ) : null}
                </th>
              ))}
              <th scope="col" className={CELLULE}>
                Total
              </th>
              <th scope="col" className={CELLULE}>
                %
              </th>
              <th scope="col" className={CELLULE}>
                <abbr title="Coefficient" className="no-underline">
                  Coef.
                </abbr>
              </th>
              <th scope="col" className={CELLULE}>
                <abbr title="Points pondérés" className="no-underline">
                  Pts
                </abbr>
              </th>
              <th scope="col" className={CELLULE}>
                <abbr title="Maximum pondéré" className="no-underline">
                  Max p.
                </abbr>
              </th>
            </tr>
          </thead>
          <tbody>
            {bloc.subjects.map((cours) => (
              <tr key={cours.class_subject_id} className="text-right">
                <th
                  scope="row"
                  className={cn(CELLULE, "text-left font-normal")}
                >
                  {cours.name}
                  {cours.is_optional ? (
                    <>
                      {" "}
                      <span title="Cours optionnel propre à cette classe">(O)</span>
                    </>
                  ) : null}
                </th>
                <td className={CELLULE}>
                  {cours.result ? court(cours.result.max) : TIRET}
                </td>
                {cours.cells.map((note, rang) => (
                  <td key={rang} className={CELLULE}>
                    <Note note={note} maximum={maxima[rang] ?? null} />
                  </td>
                ))}
                <td className={CELLULE}>
                  {cours.result
                    ? `${uneDecimale(cours.result.total)}/${court(cours.result.max)}`
                    : TIRET}
                </td>
                <td className={CELLULE}>
                  {uneDecimale(cours.result?.percentage)}
                </td>
                <td className={CELLULE}>{court(cours.coefficient)}</td>
                <td className={CELLULE}>
                  {uneDecimale(cours.result?.weighted_points)}
                </td>
                <td className={CELLULE}>
                  {uneDecimale(cours.result?.weighted_max)}
                </td>
              </tr>
            ))}
          </tbody>
          <tfoot>
            <tr className="bg-structure text-right font-semibold">
              <th
                scope="row"
                colSpan={bloc.columns.length + 3}
                className={cn(CELLULE, "text-right")}
              >
                Total pondéré
              </th>
              <td className={CELLULE}>{uneDecimale(bloc.total?.percentage)}</td>
              <td className={CELLULE} />
              <td className={CELLULE}>{uneDecimale(bloc.total?.points)}</td>
              <td className={CELLULE}>{uneDecimale(bloc.total?.max)}</td>
            </tr>
          </tfoot>
        </table>
      </div>
    </div>
  );
}

/** Maxima généraux et totaux de chaque partie de l'année et de l'année, comme au PDF. */
function TotauxAnnuels({ bulletin }: { bulletin: Instantane }) {
  const colonnes = [
    ...bulletin.blocks.map((bloc) => ({
      cle: bloc.period.id,
      nom: bloc.period.name,
      total: bloc.total,
    })),
    { cle: "annee", nom: "Année", total: bulletin.result },
  ];
  const lignes: [string, (total: Total) => string][] = [
    ["Total des points pondérés", (total) => uneDecimale(total.points)],
    ["Maxima généraux", (total) => uneDecimale(total.max)],
    ["Pourcentage", (total) => pourcentage(total.percentage)],
  ];
  return (
    <div className="overflow-x-auto">
      <table className="w-full tabular">
        <caption className="sr-only">Totaux de l&apos;année</caption>
        <thead>
          <tr className="text-right">
            <td />
            {colonnes.map(({ cle, nom }) => (
              <th key={cle} scope="col" className="px-1.5 py-1">
                {nom}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {lignes.map(([libelle, valeur]) => (
            <tr key={libelle} className="text-right">
              <th
                scope="row"
                className="border-t border-separateur py-1 pr-1.5 text-left font-normal"
              >
                {libelle}
              </th>
              {colonnes.map(({ cle, total }) => (
                <td
                  key={cle}
                  className="border-t border-separateur px-1.5 py-1 font-semibold"
                >
                  {total ? valeur(total) : TIRET}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function FeuilleBulletin({
  bulletin,
  statut,
  photo,
}: {
  bulletin: Instantane;
  statut: StatutBulletin;
  /** Photo de l'élève, si le modèle l'imprime et qu'il en a une. */
  photo?: React.ReactNode;
}) {
  const { school: ecole, student: eleve, result: resultat } = bulletin;
  const filigrane = FILIGRANES[statut];
  // Remplacé, un bulletin a tout de même été signé le jour où il a été publié.
  const emis = statut === "published" || statut === "amended";
  const assiduite = absences(bulletin.attendance);
  const classement =
    resultat.rank === null
      ? TIRET
      : resultat.ranked_count === bulletin.class_size
        ? `${ordinal(resultat.rank, eleve.gender)} / ${bulletin.class_size}`
        : `${ordinal(resultat.rank, eleve.gender)} / ${resultat.ranked_count} classés (effectif ${bulletin.class_size})`;
  const naissance = [
    eleve.birth_date ? formatDate(eleve.birth_date) : null,
    eleve.birth_place ? `à ${eleve.birth_place}` : null,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <article
      aria-label={`Bulletin de ${eleve.display_name}, ${intitule(bulletin)}`}
      className="papier relative isolate flex flex-col gap-4 overflow-hidden rounded-md bg-fond px-4 py-6 text-caption text-texte-1 md:px-5 md:py-7 2xl:px-7 print:rounded-none print:p-0"
    >
      {filigrane ? (
        <p
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 -z-1 flex -rotate-45 items-center justify-center text-filigrane font-bold text-structure select-none"
        >
          {filigrane}
        </p>
      ) : null}

      <header className="flex flex-wrap justify-between gap-x-6 gap-y-2 border-b-2 border-texte-1 pb-3">
        {/* L'adresse passe à la ligne ; les références restent à droite. */}
        <div className="flex min-w-0 flex-1 basis-72 flex-col">
          <p className="font-semibold">RÉPUBLIQUE DÉMOCRATIQUE DU CONGO</p>
          <p className="uppercase">{bulletin.ministry}</p>
          <p className="text-body font-semibold">{ecole.name}</p>
          <p className="text-texte-2">
            {joindre([ecole.address, ecole.commune, ecole.phone, ecole.email])}
          </p>
        </div>
        <div className="flex flex-col md:text-right print:text-right">
          {ecole.education_province ? (
            <p>Province éducationnelle : {ecole.education_province}</p>
          ) : null}
          {ecole.district ? <p>Sous-division : {ecole.district}</p> : null}
          {ecole.code ? <p>Code école : {ecole.code}</p> : null}
          {ecole.approval_number ? <p>Agrément : {ecole.approval_number}</p> : null}
        </div>
      </header>

      <div className="text-center">
        <h2 className="text-title font-bold">BULLETIN DE L&apos;ÉLÈVE</h2>
        <p className="text-small font-semibold">
          Année scolaire {bulletin.year.name} · {intitule(bulletin)}
        </p>
        <p>
          {joindre([
            bulletin.class.level,
            bulletin.class.section && `Section ${bulletin.class.section}`,
            bulletin.class.grade,
          ])}
        </p>
        {bulletin.amendment ? (
          <p className="italic">
            Version {bulletin.revision} · remplace le bulletin{" "}
            {bulletin.amendment.supersedes_number} · Motif :{" "}
            {bulletin.amendment.reason}
          </p>
        ) : null}
      </div>

      <div className="flex items-start gap-4 border border-separateur p-3">
        <dl className="grid min-w-0 flex-1 gap-x-8 gap-y-1 md:grid-cols-2">
          <Champ libelle="Élève" valeur={eleve.display_name} />
          <Champ libelle="Matricule" valeur={eleve.matricule} />
          <Champ
            libelle="Sexe"
            valeur={
              eleve.gender === "F"
                ? "Féminin"
                : eleve.gender === "M"
                  ? "Masculin"
                  : null
            }
          />
          <Champ libelle="Naissance" valeur={naissance} />
          <Champ libelle="Classe" valeur={bulletin.class.display_name} />
          <Champ libelle="Effectif" valeur={bulletin.class_size} />
          <Champ libelle="Titulaire" valeur={bulletin.class.homeroom_teacher} />
          <Champ libelle="N° permis" valeur={eleve.permit_number} />
        </dl>
        {photo}
      </div>

      {bulletin.blocks.map((bloc) => (
        <TableauNotes
          key={bloc.period.id}
          bloc={bloc}
          titre={bulletin.blocks.length > 1}
        />
      ))}
      <p className="text-texte-2">
        (O) cours optionnel · Pts = total × coefficient · Max p. = maximum ×
        coefficient · {TIRET} = aucune note, cours exclu des totaux
      </p>

      {bulletin.annual ? (
        <section className="border border-separateur p-3">
          <h3 className="font-semibold">SYNTHÈSE ANNUELLE</h3>
          {/* Un bulletin remis avant ces totaux se réimprime sans eux. */}
          {bulletin.template_checksum ? (
            <TotauxAnnuels bulletin={bulletin} />
          ) : (
            <dl className="grid gap-x-8 gap-y-1 md:grid-cols-3">
              {bulletin.annual.semesters.map((semestre) => (
                <Champ
                  key={semestre.period_id}
                  libelle={semestre.name}
                  valeur={pourcentage(semestre.percentage)}
                />
              ))}
            </dl>
          )}
          <p className="text-texte-2">
            Règle annuelle :{" "}
            {bulletin.annual.rule === "annual_weighted_percentage"
              ? "pourcentage pondéré annuel"
              : regleMoyenne(bulletin.annual.semesters.length)}
            .
          </p>
        </section>
      ) : null}

      <dl className="grid gap-x-8 gap-y-1 border border-separateur p-3 md:grid-cols-2">
        <Champ
          libelle={bulletin.annual ? "% annuel" : "Pourcentage"}
          valeur={pourcentage(resultat.percentage)}
        />
        {bulletin.rules.show_rank ? (
          <Champ libelle="Place" valeur={classement} />
        ) : null}
        {bulletin.decision || bulletin.annual ? (
          <Champ libelle="Décision" valeur={bulletin.decision?.label} />
        ) : null}
        {resultat.appreciation ? (
          <Champ libelle="Appréciation" valeur={resultat.appreciation} />
        ) : null}
        <Champ libelle="Conduite" valeur={bulletin.conduct} />
        <Champ libelle="Application" valeur={bulletin.application} />
        <Champ libelle={assiduite.titre} valeur={assiduite.texte} />
      </dl>
      {bulletin.footer_note ? (
        <p className="text-texte-2">{bulletin.footer_note}</p>
      ) : null}

      <div className="grid border border-separateur max-md:divide-y md:auto-cols-fr md:grid-flow-col md:divide-x divide-separateur">
        {bulletin.signatures.map((signature) => (
          <div
            key={signature.title}
            className="flex min-h-24 flex-col justify-between p-2 text-center"
          >
            <p className="font-semibold">{signature.title}</p>
            <div>
              <p>{signature.name}</p>
              {signature.dated ? (
                <p>
                  Date :{" "}
                  {signature.image_id && emis
                    ? formatDate(bulletin.issued_on)
                    : "…………………"}
                </p>
              ) : null}
            </div>
          </div>
        ))}
      </div>
      <p className="text-texte-2">
        Réf. {bulletin.number} · {bulletin.format_code} v
        {bulletin.template_version} · Édité le {formatDate(bulletin.issued_on)}
      </p>
    </article>
  );
}
