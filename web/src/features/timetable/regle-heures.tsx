"use client";

/** Ce que l'école fait d'un cours planifié au-delà de ses heures (BR-TTB-05). */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampSegmente,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import type { ReglagesHoraires } from "./types";

const CHEMIN = "/timetable/settings";

const REGLES = {
  warn: {
    choix: "Signaler",
    texte:
      "Le dépassement est signalé avant de publier ; l'emploi du temps peut l'être quand même.",
  },
  block: {
    choix: "Bloquer",
    texte:
      "Un emploi du temps qui dépasse les heures prévues ne peut pas être publié.",
  },
} as const;

const schema = z.object({ hours_policy: z.enum(["warn", "block"]) });

function FormulaireRegle({
  reglages,
  surFin,
  surRelecture,
}: {
  reglages: ReglagesHoraires;
  surFin: () => void;
  surRelecture: () => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: { hours_policy: reglages.hours_policy },
  });
  const choix = useWatch({ control: formulaire.control, name: "hours_policy" });
  const enregistrer = useEcriture<z.output<typeof schema>, ReglagesHoraires>({
    methode: "PUT",
    chemin: CHEMIN,
    corps: (saisie) => ({ ...saisie, version: reglages.version }),
    invalide: ["/timetable"],
    succes: "Règle enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      {enregistrer.error?.code === "VERSION_CONFLICT" ? (
        <Button variant="secondary" className="self-start" onClick={surRelecture}>
          Recharger la règle
        </Button>
      ) : null}
      <ChampSegmente
        nom="hours_policy"
        libelle="Quand un cours a trop d'heures"
        segments={(["warn", "block"] as const).map((valeur) => ({
          valeur,
          libelle: REGLES[valeur].choix,
        }))}
        aide={REGLES[choix].texte}
      />
      <p className="text-small text-texte-2">
        Les heures prévues de chaque cours se règlent dans la fiche de la classe.
        Un cours sans heures prévues ne dépasse jamais.
      </p>
      <ActionsFormulaire libelle="Enregistrer la règle" surAnnulation={surFin} />
    </Formulaire>
  );
}

export function RegleHeures({ gerable }: { gerable: boolean }) {
  const lecture = useLecture<ReglagesHoraires>(gerable ? CHEMIN : null);
  const [ouverte, setOuverte] = React.useState(false);
  if (!gerable) return null;
  return (
    <SectionPage titre="Heures prévues par cours">
      <EtatLecture
        lecture={lecture}
        titreErreur="La règle n'a pas pu être chargée."
        chargement={
          <SkeletonTable rows={1} columns={2} label="Chargement de la règle…" />
        }
      >
        {(reglages) => (
          <>
            <dl className="flex min-h-14 flex-wrap items-center gap-x-4 gap-y-1 py-2.5">
              <dt className="shrink-0 text-small text-texte-2 max-md:w-full md:w-45">
                Trop d&apos;heures placées
              </dt>
              <dd className="min-w-0 flex-1 text-small font-medium">
                {REGLES[reglages.hours_policy].texte}
              </dd>
              <dd className="shrink-0">
                <Button
                  variant="ghost"
                  size="sm"
                  aria-label="Modifier la règle des heures prévues"
                  onClick={() => setOuverte(true)}
                >
                  Modifier
                </Button>
              </dd>
            </dl>
            <Sheet open={ouverte} onOpenChange={setOuverte}>
              {ouverte ? (
                <SheetContent titre="Heures prévues par cours">
                  <FormulaireRegle
                    key={reglages.version}
                    reglages={reglages}
                    surFin={() => setOuverte(false)}
                    surRelecture={() => void lecture.refetch()}
                  />
                </SheetContent>
              ) : null}
            </Sheet>
          </>
        )}
      </EtatLecture>
    </SectionPage>
  );
}
