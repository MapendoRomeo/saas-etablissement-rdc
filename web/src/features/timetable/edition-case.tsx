"use client";

/** Contenu d'une case : cours, salle, déplacement et retrait. */

import * as React from "react";
import Link from "next/link";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import { CircleAlert, TriangleAlert } from "lucide-react";
import {
  ActionsFormulaire,
  Champ,
  ChampChoix,
  Formulaire,
  choixOptionnel,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { AlerteErreur } from "@/components/patterns/alerte";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture, type ErreurApi } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import {
  ConflitsAConfirmer,
  useConflitsAConfirmer,
} from "./conflits-a-confirmer";
import { formatPlage, nomJour } from "./semaine";
import type {
  CoursPlanifie,
  Creneau,
  OptionsCase,
  VueClasse,
} from "./types";
import { heures } from "./volumes";

type CoursPropose = OptionsCase["courses"][number];

const schema = z.object({
  class_subject_id: choixRequis("Choisissez un cours."),
  room_id: choixOptionnel(),
});

function LigneCours({ cours, id }: { cours: CoursPropose; id: string }) {
  const bloque = !cours.available;
  return (
    <div className="flex items-start gap-3 border-b border-separateur py-2.5 last:border-b-0">
      {/* La tranche du cahier : la couleur qu'aura le cours dans la grille. */}
      <span
        aria-hidden="true"
        className={cn(
          "w-1.5 shrink-0 self-stretch rounded-full",
          APLATS[aplatMatiere(cours.subject.name)],
        )}
      />
      <RadioGroupItem
        id={id}
        value={cours.class_subject_id}
        disabled={bloque}
        aria-describedby={`${id}-detail`}
        className="mt-0.5"
      />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <label
          htmlFor={id}
          className={cn(
            "text-small font-medium",
            bloque ? "text-texte-3" : "cursor-pointer",
          )}
        >
          {cours.subject.name}
        </label>
        <div id={`${id}-detail`} className="flex flex-col gap-0.5 text-caption">
          <span className="text-texte-2">
            {cours.teacher?.display_name ?? "Aucun enseignant affecté"}
          </span>
          {cours.busy ? (
            <span
              className={cn(
                "inline-flex items-start gap-1",
                cours.busy.blocking ? "text-danger" : "text-alerte",
              )}
            >
              {cours.busy.blocking ? (
                <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
              ) : (
                <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
              )}
              Déjà pris : {cours.busy.message}
            </span>
          ) : null}
        </div>
      </div>
      <span className="shrink-0 text-small text-texte-2 tabular">
        <span className="sr-only">Planifié : </span>
        {heures(cours.planned_hours)}
        {cours.weekly_hours ? ` sur ${heures(cours.weekly_hours)}` : ""}
      </span>
    </div>
  );
}

function AideSalle({ options }: { options: OptionsCase }) {
  const choisie = useWatch({ name: "room_id" }) as string;
  const salle = options.rooms.find((s) => s.id === choisie);
  if (!salle?.capacity || salle.capacity >= options.student_count) return null;
  return (
    <p className="-mt-4 flex items-start gap-1 text-caption text-alerte">
      <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
      {salle.capacity} places pour {options.student_count} élèves.
    </p>
  );
}

function FormulaireCase({
  classe,
  periode,
  creneau,
  options,
  version,
  surEnregistrement,
  surAnnulation,
  surRelecture,
}: {
  classe: string;
  /** Absente pour l'emploi du temps de toute l'année. */
  periode: string | undefined;
  creneau: Creneau;
  options: OptionsCase;
  version: number | null;
  surEnregistrement: (vue: VueClasse) => void;
  surAnnulation: () => void;
  surRelecture: () => void;
}) {
  const { peut } = usePermissions();
  const prefixe = React.useId();
  const actuel = options.current;
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      class_subject_id: actuel?.class_subject_id ?? "",
      room_id: actuel?.room?.id ?? "",
    },
  });
  const [coursChoisi, salleChoisie] = useWatch({
    control: formulaire.control,
    name: ["class_subject_id", "room_id"],
  });
  const conflits = useConflitsAConfirmer(`${coursChoisi} ${salleChoisie}`);
  const placer = useEcriture<z.output<typeof schema>, VueClasse>({
    methode: "PUT",
    chemin: `/timetable/classes/${classe}/entries`,
    corps: (saisie) => ({
      ...saisie,
      slot_id: creneau.id,
      period_id: periode,
      version,
      confirm_conflicts: conflits.confirme || undefined,
    }),
    apresSucces: surEnregistrement,
  });
  const sansEnseignant = options.courses.some((c) => c.teacher === null);
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) =>
        placer.mutateAsync(saisie).catch(conflits.intercepter)
      }
    >
      <Champ
        nom="class_subject_id"
        libelle="Cours"
        groupe
        aide={
          sansEnseignant ? (
            <>
              Un cours se planifie une fois confié à un enseignant.{" "}
              {peut("assignment.manage") ? (
                <Link
                  href="/personnel/affectations"
                  className="text-action underline-offset-4 hover:underline"
                >
                  Affecter les enseignants
                </Link>
              ) : null}
            </>
          ) : undefined
        }
      >
        {({ onChange, ...controle }) => (
          <RadioGroup
            {...controle}
            aria-label="Cours"
            onValueChange={onChange}
            className="gap-0"
          >
            {options.courses.map((cours) => (
              <LigneCours
                key={cours.class_subject_id}
                cours={cours}
                id={`${prefixe}${cours.class_subject_id}`}
              />
            ))}
          </RadioGroup>
        )}
      </Champ>
      <ChampChoix
        nom="room_id"
        libelle="Salle"
        facultatif
        invite="Sans salle"
        optionVide="Sans salle"
        options={options.rooms.map((salle) => ({
          valeur: salle.id,
          libelle: [
            salle.name,
            salle.busy
              ? `${salle.busy.blocking ? "occupée" : "prévue"} ${salle.busy.message}`
              : salle.capacity
                ? `${salle.capacity} places`
                : null,
          ]
            .filter(Boolean)
            .join(" · "),
          desactivee: !salle.available && salle.id !== actuel?.room?.id,
        }))}
      />
      <AideSalle options={options} />
      {placer.error?.code === "VERSION_CONFLICT" ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={surRelecture}
        >
          Recharger la grille
        </Button>
      ) : null}
      <ConflitsAConfirmer messages={conflits.messages} />
      <ActionsFormulaire
        libelle={
          conflits.confirme
            ? "Placer quand même"
            : actuel
              ? "Enregistrer le cours"
              : "Placer le cours"
        }
        surAnnulation={surAnnulation}
      />
    </Formulaire>
  );
}

function Deplacement({
  classe,
  periode,
  cours,
  creneaux,
  planifies,
  version,
  surEnregistrement,
}: {
  classe: string;
  periode: string | undefined;
  cours: CoursPlanifie;
  creneaux: readonly Creneau[];
  planifies: ReadonlyMap<string, CoursPlanifie>;
  version: number | null;
  surEnregistrement: (vue: VueClasse) => void;
}) {
  const id = React.useId();
  const [arrivee, setArrivee] = React.useState("");
  const conflits = useConflitsAConfirmer(arrivee);
  const deplacer = useEcriture<string, VueClasse>({
    methode: "PUT",
    chemin: `/timetable/classes/${classe}/entries`,
    corps: (creneau) => ({
      slot_id: creneau,
      from_slot_id: cours.slot_id,
      class_subject_id: cours.class_subject_id,
      room_id: cours.room?.id ?? null,
      period_id: periode,
      version,
      confirm_conflicts: conflits.confirme || undefined,
    }),
    apresSucces: surEnregistrement,
  });
  const verbe = arrivee && planifies.has(arrivee) ? "Échanger" : "Déplacer";
  return (
    <section
      aria-label="Déplacer le cours"
      className="flex flex-col gap-3 border-t border-separateur pt-5"
    >
      <FormField
        id={id}
        label="Déplacer vers"
        help="Si la case est occupée, les deux cours sont échangés."
      >
        {(controle) => (
          <div className="flex flex-wrap gap-2">
            <Select value={arrivee} onValueChange={setArrivee}>
              <SelectTrigger {...controle} className="min-w-0 flex-1 basis-60">
                <SelectValue placeholder="Choisir une case…" />
              </SelectTrigger>
              <SelectContent>
                {creneaux
                  .filter((c) => c.id !== cours.slot_id)
                  .map((c) => (
                    <SelectItem key={c.id} value={c.id}>
                      {`${nomJour(c.day_of_week)} ${formatPlage(c.start_time, c.end_time)} · ${planifies.get(c.id)?.subject.name ?? "libre"}`}
                    </SelectItem>
                  ))}
              </SelectContent>
            </Select>
            <Button
              variant="secondary"
              size="lg"
              disabled={!arrivee}
              loading={deplacer.isPending}
              loadingText="Déplacement…"
              onClick={() =>
                deplacer.mutate(arrivee, {
                  onError: (erreur) => {
                    if (erreur.code === "DRAFT_CONFLICT") {
                      conflits.intercepter(erreur);
                    }
                  },
                })
              }
            >
              {conflits.confirme ? `${verbe} quand même` : verbe}
            </Button>
          </div>
        )}
      </FormField>
      <ConflitsAConfirmer messages={conflits.messages} />
      {deplacer.error && deplacer.error.code !== "DRAFT_CONFLICT" ? (
        <AlerteErreur
          titre={deplacer.error.message}
          details={deplacer.error.details}
          requestId={deplacer.error.requestId}
        />
      ) : null}
    </section>
  );
}

export function EditionCase({
  vue,
  creneau,
  planifies,
  surFermeture,
  surEnregistrement,
  surRelecture,
  surRetrait,
  retrait,
}: {
  /** Emploi du temps affiché : brouillon, ou version publiée à reprendre. */
  vue: VueClasse;
  creneau: Creneau | null;
  planifies: ReadonlyMap<string, CoursPlanifie>;
  surFermeture: () => void;
  surEnregistrement: (vue: VueClasse) => void;
  /** Reprend la grille du serveur, modifiée entre-temps. */
  surRelecture: () => void;
  surRetrait: (cours: CoursPlanifie) => void;
  retrait: { enCours: boolean; erreur: ErreurApi | null };
}) {
  const classe = vue.class.id;
  const periode = vue.period?.id;
  const options = useLecture<OptionsCase>(
    creneau ? `/timetable/classes/${classe}/options` : null,
    {
      parametres: { slot_id: creneau?.id, period_id: periode },
      fraicheur: 0,
    },
  );
  const version = vue.status === "draft" ? vue.version : null;
  const cours = creneau ? planifies.get(creneau.id) : undefined;
  return (
    <Sheet
      open={creneau !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      {creneau ? (
        <SheetContent
          titre={`${nomJour(creneau.day_of_week)}, ${formatPlage(creneau.start_time, creneau.end_time)}`}
          description={`${vue.class.display_name} · ${creneau.label}`}
        >
          <EtatLecture
            lecture={options}
            titreErreur="Les cours possibles n'ont pas pu être chargés."
            chargement={
              <SkeletonTable rows={5} label="Chargement des cours…" />
            }
            estVide={(o) => o.courses.length === 0}
            vide={
              <EmptyState
                title="Cette classe n'a pas encore de cours."
                description="Ajoutez les matières de la classe avant de les planifier."
                action={
                  <Button asChild variant="secondary">
                    <Link href={`/scolarite/classes/${classe}`}>
                      Ouvrir la classe
                    </Link>
                  </Button>
                }
              />
            }
          >
            {(donnees) => (
              <div className="flex flex-col gap-6">
                <FormulaireCase
                  key={`${creneau.id}-${donnees.current?.id ?? "libre"}`}
                  classe={classe}
                  periode={periode}
                  creneau={creneau}
                  options={donnees}
                  version={version}
                  surEnregistrement={surEnregistrement}
                  surAnnulation={surFermeture}
                  surRelecture={surRelecture}
                />
                {cours ? (
                  <>
                    <Deplacement
                      classe={classe}
                      periode={periode}
                      cours={cours}
                      creneaux={vue.slots}
                      planifies={planifies}
                      version={version}
                      surEnregistrement={surEnregistrement}
                    />
                    {retrait.erreur ? (
                      <AlerteErreur
                        titre={retrait.erreur.message}
                        requestId={retrait.erreur.requestId}
                      />
                    ) : null}
                    <Button
                      variant="danger"
                      className="self-start"
                      loading={retrait.enCours}
                      loadingText="Retrait…"
                      onClick={() => surRetrait(cours)}
                    >
                      Retirer le cours
                    </Button>
                  </>
                ) : null}
              </div>
            )}
          </EtatLecture>
        </SheetContent>
      ) : null}
    </Sheet>
  );
}
