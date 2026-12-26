"use client";

/**
 * Notes manquantes (UX-ASM-07) : chaque évaluation passée et incomplète, qui doit la
 * compléter, et la relance que la direction lui envoie, une fois par jour au plus.
 */

import * as React from "react";
import { BellRing, CircleCheck } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { PastilleMatiere } from "@/features/assessment/matiere";
import { compter } from "@/features/assessment/outils";
import type {
  ClasseRef,
  EvaluationIncomplete,
  Liste,
} from "@/features/assessment/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { useAnnee, usePermissions, useSession } from "@/lib/session";

type Relance = { reminded: number; teachers: number; skipped: number };

/** Pourquoi une ligne n'a pas de bouton, quand la direction pourrait s'y attendre. */
function sansRelance(evaluation: EvaluationIncomplete): string {
  if (evaluation.reminded_today) return "Relancé aujourd'hui";
  if (!evaluation.period.open) return "Période fermée";
  if (!evaluation.teacher) return "Sans enseignant";
  return evaluation.teacher.has_account ? "" : "Sans compte";
}

export function EcranNotesManquantes() {
  const session = useSession();
  const { peut } = usePermissions();
  const { annee, estCourante } = useAnnee();
  const direction = peut("grade.publish");
  const parametres = { year_id: annee?.id };
  const liste = useListe<EvaluationIncomplete>(
    annee ? "/assessment/missing-marks" : null,
    { filtres: ["period_id", "class_id"], parametres },
  );
  const classes = useLecture<Liste<ClasseRef>>(
    annee && direction && peut("academic.class.read")
      ? "/academics/classes"
      : null,
    { parametres },
  );
  const relancer = useEcriture<string[], Relance>({
    chemin: "/assessment/missing-marks/remind",
    corps: (evaluation_ids) => ({ evaluation_ids }),
    invalide: ["/assessment/missing-marks"],
    succes: ({ teachers, reminded }) =>
      `${compter(teachers, "enseignant prévenu", "enseignants prévenus")}, pour ${compter(reminded, "évaluation")}.`,
  });
  const evaluations = liste.lecture.data?.items ?? [];
  const relancables = evaluations.filter((e) => e.can_remind);
  const nombreClasses = classes.data?.items.length ?? 0;

  return (
    <CorpsPage>
      <EntetePage
        titre="Notes manquantes"
        precision={annee?.name}
        actions={
          relancables.length > 1 ? (
            <Button
              loading={relancer.isPending}
              onClick={() => relancer.mutate(relancables.map((e) => e.id))}
            >
              <BellRing aria-hidden="true" className="size-4.5" />
              Relancer pour ces {relancables.length} évaluations
            </Button>
          ) : null
        }
      />
      <p className="max-w-texte text-small text-texte-2">
        {direction
          ? "Évaluations passées où un élève n'a ni note ni absence. Relancer envoie un avis à l'enseignant, une fois par jour au plus."
          : "Vos évaluations passées où un élève n'a ni note ni absence."}
      </p>
      {relancer.error ? (
        <AlerteErreur
          titre={relancer.error.message}
          requestId={relancer.error.requestId}
        />
      ) : null}
      <TableauListe
        liste={liste}
        legende="Évaluations incomplètes"
        entite={{ singulier: "évaluation", pluriel: "évaluations" }}
        filtres={[
          ...(estCourante && session.periods.length > 0
            ? [
                {
                  cle: "period_id",
                  libelle: "Période",
                  options: session.periods.map((p) => ({
                    valeur: p.id,
                    libelle: p.name,
                  })),
                },
              ]
            : []),
          ...(nombreClasses > 1
            ? [
                {
                  cle: "class_id",
                  libelle: "Classe",
                  options: (classes.data?.items ?? []).map((c) => ({
                    valeur: c.id,
                    libelle: c.display_name,
                  })),
                },
              ]
            : []),
        ]}
        cle={(e) => e.id}
        href={(e) => `/enseignement/evaluations/${e.id}`}
        colonnes={[
          {
            cle: "title",
            titre: "Évaluation",
            rendu: (e) => (
              <span className="flex items-center gap-3">
                <PastilleMatiere nom={e.subject.name} />
                <span className="min-w-0 break-words">{e.title}</span>
              </span>
            ),
          },
          {
            cle: "course",
            titre: "Cours",
            rendu: (e) => `${e.subject.name}, ${e.class.display_name}`,
          },
          {
            cle: "teacher",
            titre: "Enseignant",
            rendu: (e) => e.teacher?.display_name ?? "Sans enseignant",
          },
          {
            cle: "date",
            titre: "Date",
            mobile: "precision",
            className: "whitespace-nowrap",
            rendu: (e) => (
              <span className="flex flex-wrap items-baseline gap-x-1.5 tabular md:flex-col">
                <span>{formatDate(e.evaluation_date)}</span>
                <span className="text-caption text-texte-2">
                  {e.period.name}
                </span>
              </span>
            ),
          },
          {
            cle: "missing",
            titre: "Manquantes",
            alignement: "droite",
            mobile: "valeur",
            className: "whitespace-nowrap",
            rendu: (e) => `${e.missing_count} sur ${e.student_count}`,
          },
        ]}
        actions={
          direction
            ? (e) =>
                e.can_remind ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    aria-label={`Relancer ${e.teacher?.display_name ?? "l'enseignant"} pour ${e.title}`}
                    disabled={relancer.isPending}
                    onClick={() => relancer.mutate([e.id])}
                  >
                    Relancer
                  </Button>
                ) : (
                  <span className="text-caption whitespace-nowrap text-texte-2">
                    {sansRelance(e)}
                  </span>
                )
            : undefined
        }
        vide={
          <EmptyState
            icon={CircleCheck}
            title="Aucune note ne manque."
            description="Chaque évaluation passée des périodes ouvertes est complète."
          />
        }
      />
    </CorpsPage>
  );
}
