"use client";

/** Création et modification d'une évaluation (US-11-02). */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampRecherche,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  dateRequise,
  decimalRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { enChamp } from "@/features/assessment/outils";
import type {
  CategorieCours,
  Cours,
  DetailCours,
  Evaluation,
  PeriodeCours,
} from "@/features/assessment/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { aujourdhui, formatDate, formatDecimal } from "@/lib/format";

const positif = (message: string) =>
  decimalRequis(message, 9999.99).refine((v) => Number(v) > 0, message);

const schema = z.object({
  title: texteRequis("Donnez un titre à l'évaluation.", 150),
  category_id: choixRequis("Choisissez une catégorie."),
  period_id: choixRequis("Choisissez une période."),
  evaluation_date: dateRequise("Indiquez la date de l'évaluation."),
  max_score: positif("Indiquez un maximum supérieur à zéro."),
  weight: positif("Indiquez un poids supérieur à zéro."),
});

const nomCours = (cours: Cours) =>
  `${cours.subject.name}, ${cours.class.display_name}`;

/** Le maximum propre à la période s'il y en a un ; celui d'un examen vaut pour tout
    son semestre. */
function maximumDeLaPeriode(
  { kind, max_score, period_maxima }: CategorieCours,
  periode: PeriodeCours | undefined,
): string {
  const cible =
    kind === "continuous"
      ? periode?.id
      : (periode?.parent_period_id ?? periode?.id);
  return (
    period_maxima.find((propre) => propre.period_id === cible)?.max_score ??
    max_score
  );
}

/** Période de travaux journaliers ouverte à la date du jour, sinon la première. */
function periodeProposee(periodes: PeriodeCours[]): PeriodeCours | undefined {
  const parents = new Set(periodes.map((p) => p.parent_period_id));
  const ouvertes = periodes.filter((p) => p.open && !parents.has(p.id));
  const jour = aujourdhui();
  return (
    ouvertes.find((p) => p.start_date <= jour && jour <= p.end_date) ??
    ouvertes[0]
  );
}

/** La date du jour si elle est dans la période, sinon son dernier jour. */
function dateProposee(periode: PeriodeCours | undefined): string {
  if (!periode) return "";
  const jour = aujourdhui();
  if (jour < periode.start_date) return periode.start_date;
  return jour > periode.end_date ? periode.end_date : jour;
}

function Champs({
  cours,
  evaluation,
  surFin,
  surAnnulation,
}: {
  cours: DetailCours;
  evaluation?: Evaluation;
  surFin: (evaluation: Evaluation) => void;
  surAnnulation: () => void;
}) {
  const proposee = periodeProposee(cours.periods);
  const categories = cours.scheme?.categories ?? [];
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      title: evaluation?.title ?? "",
      category_id:
        evaluation?.category.id ??
        categories.find((c) => c.kind === "continuous")?.id ??
        "",
      period_id: evaluation?.period.id ?? proposee?.id ?? "",
      evaluation_date: evaluation?.evaluation_date ?? dateProposee(proposee),
      max_score: enChamp(evaluation?.max_score ?? "20"),
      weight: enChamp(evaluation?.weight ?? "1"),
    },
  });
  const enregistrer = useEcriture<z.output<typeof schema>, Evaluation>({
    methode: evaluation ? "PUT" : "POST",
    chemin: evaluation
      ? `/assessment/evaluations/${evaluation.id}`
      : "/assessment/evaluations",
    corps: (saisie) =>
      evaluation
        ? { ...saisie, version: evaluation.version }
        : { ...saisie, class_subject_id: cours.class_subject_id },
    invalide: ["/assessment"],
    succes: evaluation ? "Évaluation modifiée." : "Évaluation créée.",
    apresSucces: surFin,
  });
  const [categorieId, periodeId] = useWatch({
    control: formulaire.control,
    name: ["category_id", "period_id"],
  });
  const categorie = categories.find((c) => c.id === categorieId);
  const periode = cours.periods.find((p) => p.id === periodeId);
  const maximum = categorie
    ? maximumDeLaPeriode(categorie, periode)
    : undefined;
  const parents = new Set(cours.periods.map((p) => p.parent_period_id));

  if (!cours.scheme || categories.length === 0) {
    return (
      <Alerte ton="attention" titre="Aucun barème n'est configuré pour cette classe.">
        La direction doit d&apos;abord fixer les maxima dans Configuration,
        Notation. Sans barème, une évaluation ne peut pas être ramenée au
        bulletin.
      </Alerte>
    );
  }
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampTexte
        nom="title"
        libelle="Titre"
        maxLength={150}
        placeholder="Interrogation 1"
      />
      <ChampChoix
        nom="category_id"
        libelle="Catégorie"
        options={categories.map((c) => ({ valeur: c.id, libelle: c.name }))}
        aide={
          maximum
            ? `Ramenée à ${formatDecimal(maximum)} points au bulletin, avec les autres évaluations de la catégorie.`
            : undefined
        }
      />
      <ChampChoix
        nom="period_id"
        libelle="Période"
        options={cours.periods
          .filter(
            (p) =>
              // Les travaux journaliers se rattachent à une période, pas au
              // semestre qui la contient.
              categorie?.kind !== "continuous" || !parents.has(p.id),
          )
          .map((p) => ({
            valeur: p.id,
            libelle: p.open ? p.name : `${p.name} (fermée)`,
            desactivee: !p.open,
          }))}
      />
      <ChampDate
        nom="evaluation_date"
        libelle="Date"
        min={periode?.start_date}
        max={periode?.end_date}
        aide={
          periode
            ? `Entre le ${formatDate(periode.start_date)} et le ${formatDate(periode.end_date)}.`
            : undefined
        }
      />
      <RangeeChamps>
        <ChampTexte
          nom="max_score"
          libelle="Note maximale"
          inputMode="decimal"
        />
        <ChampTexte
          nom="weight"
          libelle="Poids"
          inputMode="decimal"
          aide="Par rapport aux autres évaluations de la catégorie."
        />
      </RangeeChamps>
      <ActionsFormulaire
        libelle={evaluation ? "Enregistrer l'évaluation" : "Créer l'évaluation"}
        surAnnulation={surAnnulation}
      />
    </Formulaire>
  );
}

export type FormulaireEvaluationProps = {
  /** Évaluation à modifier ; absente pour une création. */
  evaluation?: Evaluation;
  /** Année où chercher le cours d'une nouvelle évaluation. */
  annee?: string;
  /** Cours choisi d'office pour une nouvelle évaluation. */
  coursInitial?: Cours;
  surFin: (evaluation: Evaluation) => void;
  surAnnulation: () => void;
};

const schemaCours = z.object({ class_subject_id: z.string() });

export function FormulaireEvaluation({
  evaluation,
  annee,
  coursInitial,
  surFin,
  surAnnulation,
}: FormulaireEvaluationProps) {
  const initial =
    evaluation?.class_subject_id ?? coursInitial?.class_subject_id ?? null;
  const [choisi, setChoisi] = React.useState<string | null>(initial);
  const detail = useLecture<DetailCours>(
    choisi ? `/assessment/courses/${choisi}` : null,
  );
  const choixCours = useFormulaire({
    schema: schemaCours,
    valeurs: { class_subject_id: initial ?? "" },
  });
  return (
    <div className="flex flex-col gap-6">
      {evaluation ? null : (
        <Formulaire formulaire={choixCours} surEnvoi={() => undefined}>
          <ChampRecherche<Cours>
            nom="class_subject_id"
            libelle="Cours"
            chemin="/assessment/courses"
            parametres={{ year_id: annee, can_create: true }}
            initial={coursInitial}
            cleDe={(c) => c.class_subject_id}
            libelleDe={nomCours}
            surChoix={(c) => setChoisi(c?.class_subject_id ?? null)}
          />
        </Formulaire>
      )}
      {choisi ? (
        <EtatLecture
          lecture={detail}
          chargement={<SkeletonTable rows={4} columns={1} />}
          titreErreur="Le cours n'a pas pu être chargé."
        >
          {(cours) => (
            <Champs
              key={cours.class_subject_id}
              cours={cours}
              evaluation={evaluation}
              surFin={surFin}
              surAnnulation={surAnnulation}
            />
          )}
        </EtatLecture>
      ) : (
        <p className="text-small text-texte-2">
          Choisissez d&apos;abord le cours concerné.
        </p>
      )}
    </div>
  );
}
