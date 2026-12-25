"use client";

/**
 * Ce que la paie d'un mois reprend : absences non payées et quantités. Rappel
 * dans la préparation du cycle, et jours de travail quand une absence les exige.
 */

import * as React from "react";
import Link from "next/link";
import { CalendarMinus2 } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type {
  CycleDetail,
  Variable,
  VariablesDuMois,
} from "@/features/paie/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDecimal, parseLocalizedNumber } from "@/lib/format";

export const AIDE_JOURS_DE_TRAVAIL =
  "Un jour non payé vaut le salaire mensuel divisé par ce nombre.";

export function useVariables(mois: string | null) {
  return useLecture<VariablesDuMois>(mois ? "/payroll/variables" : null, {
    parametres: { month: mois },
  });
}

/** « 3 absences et 2 lots d'heures seront repris » ; `null` s'il n'y a rien. */
export function phraseReprise(variables: readonly Variable[]): string | null {
  const quantites = variables.filter(({ kind }) => kind === "quantity");
  const absences = variables.length - quantites.length;
  if (variables.length === 0) return null;
  const enHeures = quantites.every(({ component }) =>
    component?.unit_label.startsWith("heure"),
  );
  const s = (nombre: number) => (nombre > 1 ? "s" : "");
  const sujet = [
    absences > 0 && `${absences} absence${s(absences)}`,
    quantites.length > 0 &&
      (enHeures
        ? `${quantites.length} lot${s(quantites.length)} d'heures`
        : `${quantites.length} élément${s(quantites.length)} à l'unité`),
  ]
    .filter(Boolean)
    .join(" et ");
  const verbe = variables.length > 1 ? "seront" : "sera";
  const accord = quantites.length > 0 ? "repris" : `reprise${s(absences)}`;
  return `${sujet} ${verbe} ${accord}`;
}

/** Nombre de jours saisi, prêt pour l'API ; `null` s'il n'est pas utilisable. */
export function lireJours(saisie: string): string | null {
  const jours = parseLocalizedNumber(saisie);
  return jours !== null && jours > 0 && jours <= 31
    ? saisie.replace(/\s/g, "").replace(",", ".")
    : null;
}

/** Absences et heures du mois d'un cycle que l'on peut encore calculer. */
export function RappelVariables({
  cycle,
  surJours,
}: {
  cycle: CycleDetail;
  surJours: () => void;
}) {
  const mois = cycle.period_start.slice(0, 7);
  const lecture = useVariables(mois);
  // Un échec ne cache rien : le calcul signale lui-même ce qui manque.
  if (!lecture.data) return null;
  const ecartes = new Set(cycle.exclusions.map(({ employee }) => employee.id));
  const reprises = lecture.data.items.filter(
    ({ employee }) => !ecartes.has(employee.id),
  );
  const phrase = phraseReprise(reprises);
  const absences = reprises.some(({ kind }) => kind === "absence");
  return (
    <section
      aria-label="Absences et heures du mois"
      className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg bg-structure p-4 text-small"
    >
      <CalendarMinus2
        aria-hidden="true"
        strokeWidth={1.9}
        className="size-5 shrink-0 self-start text-texte-2"
      />
      <div className="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
        <p className="font-semibold">
          {phrase
            ? `${phrase} au calcul.`
            : "Aucune absence ni heure n'est saisie pour ce mois."}
        </p>
        {absences ? (
          <p className="text-texte-2">
            {cycle.working_days
              ? `Jours de travail du mois : ${formatDecimal(cycle.working_days)}.`
              : "Il manque les jours de travail du mois pour retenir les absences."}
          </p>
        ) : null}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        {absences ? (
          <Button variant="secondary" onClick={surJours}>
            {cycle.working_days
              ? "Changer les jours de travail"
              : "Indiquer les jours de travail"}
          </Button>
        ) : null}
        <Button asChild variant="ghost">
          <Link href={`/personnel/paie/rubriques?onglet=variables&mois=${mois}`}>
            {phrase ? "Voir la liste" : "En saisir"}
          </Link>
        </Button>
      </div>
    </section>
  );
}

const schemaJours = z.object({
  working_days: z
    .string()
    .refine(
      (saisie) => lireJours(saisie) !== null,
      "Indiquez un nombre de jours, de 1 à 31.",
    ),
});

function FormulaireJours({
  jours,
  surFermeture,
  surEnvoi,
}: {
  jours: string | null;
  surFermeture: () => void;
  surEnvoi: (jours: string) => Promise<unknown>;
}) {
  const formulaire = useFormulaire({
    schema: schemaJours,
    valeurs: { working_days: jours?.replace(".", ",") ?? "" },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async ({ working_days }) => {
        await surEnvoi(lireJours(working_days) ?? "");
        surFermeture();
      }}
    >
      <ChampTexte
        nom="working_days"
        libelle="Jours de travail du mois"
        aide={AIDE_JOURS_DE_TRAVAIL}
        inputMode="decimal"
        maxLength={5}
      />
      <ActionsFormulaire
        libelle="Enregistrer et calculer"
        libelleEnCours="Calcul en cours…"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

/** Demande les jours de travail, puis recalcule le cycle avec eux. */
export function DialogueJours({
  cycle,
  ouvert,
  surFermeture,
  surEnvoi,
}: {
  cycle: CycleDetail;
  ouvert: boolean;
  surFermeture: () => void;
  surEnvoi: (jours: string) => Promise<unknown>;
}) {
  return (
    <Dialog
      open={ouvert}
      onOpenChange={(prochain) => {
        if (!prochain) surFermeture();
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Jours de travail du mois</DialogTitle>
          <DialogDescription>
            Des absences non payées sont saisies pour ce mois. Indiquez combien
            de jours l&apos;école travaille ce mois-ci.
          </DialogDescription>
        </DialogHeader>
        <FormulaireJours
          jours={cycle.working_days}
          surFermeture={surFermeture}
          surEnvoi={surEnvoi}
        />
      </DialogContent>
    </Dialog>
  );
}
