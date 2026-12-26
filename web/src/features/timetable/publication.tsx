"use client";

import * as React from "react";
import { toast } from "sonner";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ListeDefinitions } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { formatDate } from "@/lib/format";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatPlage, ecartHeures, nomJour } from "./semaine";
import { Signalements, compter } from "./signalements";
import type {
  CoursPlanifie,
  PeriodeHoraire,
  Recapitulatif,
  Reference,
  VueClasse,
} from "./types";
import { heures } from "./volumes";

function moment(cours: CoursPlanifie): string {
  return `${nomJour(cours.day_of_week).toLowerCase()} ${formatPlage(cours.start_time, cours.end_time)}`;
}

/** Ce qui change pour la classe, au plus une ligne par case. */
function lignesChangements({ changes }: Recapitulatif): string[] {
  return [
    ...changes.modified.map(({ before, after }) =>
      before.class_subject_id === after.class_subject_id
        ? `${after.subject.name}, ${moment(after)} : ${[
            before.teacher.id !== after.teacher.id
              ? `avec ${after.teacher.display_name}`
              : null,
            before.room?.id !== after.room?.id
              ? (after.room?.name ?? "sans salle")
              : null,
          ]
            .filter(Boolean)
            .join(", ")}`
        : `${after.subject.name} remplace ${before.subject.name}, ${moment(after)}`,
    ),
    ...changes.added.map((c) => `${c.subject.name} ajouté, ${moment(c)}`),
    ...changes.removed.map((c) => `${c.subject.name} retiré, ${moment(c)}`),
  ];
}

export function resumeDestinataires({
  teachers,
  families,
}: {
  teachers: number;
  families: number;
}): string {
  if (teachers + families === 0) return "Personne à prévenir";
  return [
    teachers > 0 ? compter(teachers, "enseignant", "enseignants") : null,
    families > 0
      ? compter(families, "compte famille", "comptes familles")
      : null,
  ]
    .filter(Boolean)
    .join(" et ");
}

function Contenu({ recap }: { recap: Recapitulatif }) {
  const changements = lignesChangements(recap);
  const ecarts = recap.courses.filter((c) => {
    const ecart = ecartHeures(c.planned_hours, c.weekly_hours);
    return ecart !== null && ecart !== 0;
  });
  return (
    <div className="flex flex-col gap-4">
      <Signalements conflits={recap.conflicts} anomalies={recap.issues} />
      {recap.hours.exceeded.length > 0 ? (
        <Alerte
          ton={recap.hours.blocking ? "danger" : "attention"}
          titre={
            recap.hours.blocking
              ? "Des cours dépassent leurs heures prévues : à corriger avant de publier."
              : "Des cours dépassent leurs heures prévues."
          }
        >
          <ul className="flex flex-col gap-1">
            {recap.hours.exceeded.map((cours) => (
              <li key={cours.class_subject_id}>{cours.message}</li>
            ))}
          </ul>
        </Alerte>
      ) : null}
      <ListeDefinitions
        elements={[
          {
            libelle: "Séances",
            valeur: compter(recap.entry_count, "séance", "séances"),
          },
          {
            libelle: "Version actuelle",
            valeur: recap.published
              ? `Version ${recap.published.revision}, conservée dans l'historique`
              : recap.followed
                ? `Version ${recap.followed.revision}, gardée le reste de l'année`
                : "Aucune : première publication",
          },
          {
            libelle: "Changements",
            valeur:
              recap.published === null && recap.followed === null ? (
                "Tout l'emploi du temps"
              ) : changements.length === 0 ? (
                "Aucun"
              ) : (
                <ul className="flex max-h-48 flex-col gap-1 overflow-y-auto">
                  {changements.map((ligne) => (
                    <li key={ligne}>{ligne}</li>
                  ))}
                </ul>
              ),
          },
          {
            libelle: "Heures",
            valeur:
              ecarts.length === 0 ? (
                "Conformes aux heures prévues"
              ) : (
                <ul className="flex max-h-48 flex-col gap-1 overflow-y-auto">
                  {ecarts.map((c) => (
                    <li key={c.class_subject_id}>
                      {c.subject.name} : {heures(c.planned_hours)} sur{" "}
                      {heures(c.weekly_hours)}
                    </li>
                  ))}
                </ul>
              ),
          },
          {
            libelle: "Personnes prévenues",
            valeur: resumeDestinataires(recap.recipients),
          },
        ]}
      />
    </div>
  );
}

/** Récapitulatif, puis publication : ce qui change, pour qui, et les écarts. */
export function DialoguePublication({
  classe,
  periode,
  ouvert,
  surFermeture,
  surPublication,
}: {
  classe: Reference;
  periode: PeriodeHoraire | null;
  ouvert: boolean;
  surFermeture: () => void;
  surPublication: (vue: VueClasse) => void;
}) {
  const chemin = `/timetable/classes/${classe.id}`;
  const recap = useLecture<Recapitulatif>(ouvert ? `${chemin}/review` : null, {
    parametres: { period_id: periode?.id },
    fraicheur: 0,
  });
  const publier = useEcriture<number, VueClasse>({
    chemin: (version) =>
      `${chemin}/publish?version=${version}${periode ? `&period_id=${periode.id}` : ""}`,
    corps: () => undefined,
    apresSucces: (vue) => {
      const prevenus = vue.notified ?? { teachers: 0, families: 0 };
      toast.success(
        `Emploi du temps publié. ${resumeDestinataires(prevenus)}${prevenus.teachers + prevenus.families > 0 ? " : prévenus." : "."}`,
      );
      surPublication(vue);
    },
  });
  // Un refus peut venir d'une publication faite entre-temps : le récapitulatif
  // relu l'explique.
  const { refetch } = recap;
  const refus = publier.error;
  React.useEffect(() => {
    if (refus) void refetch();
  }, [refus, refetch]);

  return (
    <Dialog
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant && !publier.isPending) {
          publier.reset();
          surFermeture();
        }
      }}
    >
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>
            Publier l&apos;emploi du temps de {classe.display_name}
            {periode ? `, ${periode.name}` : ""}
          </DialogTitle>
          <DialogDescription>
            {periode
              ? `Enseignants et familles de la classe suivront cette version du ${formatDate(periode.start_date)} au ${formatDate(periode.end_date)}.`
              : "La version publiée devient visible des enseignants et des familles de la classe."}
          </DialogDescription>
        </DialogHeader>
        {publier.error ? (
          <AlerteErreur
            titre={publier.error.message}
            details={publier.error.details}
            requestId={publier.error.requestId}
          />
        ) : null}
        <EtatLecture
          lecture={recap}
          titreErreur="Le récapitulatif n'a pas pu être préparé."
          chargement={
            <SkeletonTable rows={4} label="Vérification de l'emploi du temps…" />
          }
        >
          {(donnees) => <Contenu recap={donnees} />}
        </EtatLecture>
        <DialogFooter>
          <Button
            variant="secondary"
            disabled={publier.isPending}
            onClick={() => {
              publier.reset();
              surFermeture();
            }}
          >
            {recap.data && !recap.data.ready ? "Revenir au brouillon" : "Annuler"}
          </Button>
          {recap.data?.ready ? (
            <Button
              loading={publier.isPending}
              loadingText="Publication…"
              onClick={() => publier.mutate(recap.data.version)}
            >
              Publier l&apos;emploi du temps
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
