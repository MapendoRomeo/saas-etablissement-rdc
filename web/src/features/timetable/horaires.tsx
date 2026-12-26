"use client";

/** Heures de cours de la semaine, communes ou propres à un niveau. */

import * as React from "react";
import { toast } from "sonner";
import { CalendarClock } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { appelApi } from "@/lib/api/client";
import { ErreurApi, useInvalider, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import { BlocSeance } from "./cours-affiche";
import { GrilleSemaine } from "./grille-semaine";
import {
  FormulaireCreneau,
  FormulaireDuplication,
  FormulaireJournee,
} from "./horaires-formulaires";
import { RegleHeures } from "./regle-heures";
import type { Creneau, ListeCreneaux, Niveau } from "./types";

const COMMUN = "commun";

type Ouverture =
  | { genre: "creneau"; creneau: Creneau | null }
  | { genre: "journee" }
  | { genre: "duplication" };

/** Recopie l'horaire commun, jour par jour, dans celui d'un niveau. */
async function copierHoraireCommun(
  niveau: Niveau,
  jours: readonly number[],
): Promise<void> {
  for (const jour of jours) {
    const copie = await appelApi("POST", "/timetable/slots/duplicate", {
      corps: {
        education_level_id: null,
        day_of_week: jour,
        target_level_id: niveau.id,
        target_days: [jour],
      },
    });
    if (!copie.ok) throw new ErreurApi(copie);
  }
}

function SansHorairePropre({
  niveau,
  joursCommuns,
  gerable,
  surComposition,
}: {
  niveau: Niveau;
  joursCommuns: readonly number[];
  gerable: boolean;
  surComposition: () => void;
}) {
  const invalider = useInvalider();
  const [enCours, setEnCours] = React.useState(false);
  const [erreur, setErreur] = React.useState<ErreurApi | null>(null);
  async function partirDuCommun() {
    setEnCours(true);
    setErreur(null);
    try {
      await copierHoraireCommun(niveau, joursCommuns);
      toast.success(`${niveau.name} : horaire propre créé.`);
    } catch (echec) {
      if (!(echec instanceof ErreurApi)) throw echec;
      setErreur(echec);
    } finally {
      setEnCours(false);
      await invalider("/timetable");
    }
  }
  return (
    <>
      {erreur ? (
        <AlerteErreur titre={erreur.message} requestId={erreur.requestId} />
      ) : null}
      <EmptyState
        title={
          joursCommuns.length > 0
            ? `${niveau.name} suit l'horaire commun.`
            : `${niveau.name} n'a pas encore d'horaire.`
        }
        description="Donnez-lui son propre horaire si ses heures de cours sont différentes."
        action={
          gerable ? (
            joursCommuns.length > 0 ? (
              <Button
                variant="secondary"
                loading={enCours}
                loadingText="Copie…"
                onClick={() => void partirDuCommun()}
              >
                Partir de l&apos;horaire commun
              </Button>
            ) : (
              <Button variant="secondary" onClick={surComposition}>
                Composer une journée
              </Button>
            )
          ) : undefined
        }
      />
    </>
  );
}

function Semaine({ liste, gerable }: { liste: ListeCreneaux; gerable: boolean }) {
  const [choix, setChoix] = React.useState(COMMUN);
  const [ouverture, setOuverture] = React.useState<Ouverture | null>(null);
  const invalider = useInvalider();
  const fermer = () => setOuverture(null);
  const niveau = liste.levels.find((n) => n.id === choix) ?? null;
  const actifs = liste.items.filter((c) => c.active);
  const creneaux = actifs.filter(
    (c) => c.education_level_id === (niveau?.id ?? null),
  );
  const jours = [...new Set(creneaux.map((c) => c.day_of_week))].sort(
    (a, b) => a - b,
  );
  const joursCommuns = [
    ...new Set(
      actifs
        .filter((c) => c.education_level_id === null)
        .map((c) => c.day_of_week),
    ),
  ].sort((a, b) => a - b);
  const composer = () => setOuverture({ genre: "journee" });
  const edite = ouverture?.genre === "creneau" ? ouverture.creneau : null;

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <ChoixSegmente
          libelle="Horaire"
          segments={[
            { valeur: COMMUN, libelle: "Commun" },
            ...liste.levels.map((n) => ({ valeur: n.id, libelle: n.name })),
          ]}
          valeur={niveau?.id ?? COMMUN}
          surChangement={setChoix}
        />
        {gerable && creneaux.length > 0 ? (
          <div className="flex flex-wrap gap-2">
            <Button variant="ghost" onClick={composer}>
              Composer une journée
            </Button>
            <Button
              variant="secondary"
              onClick={() => setOuverture({ genre: "duplication" })}
            >
              Recopier une journée
            </Button>
            <Button
              onClick={() => setOuverture({ genre: "creneau", creneau: null })}
            >
              Ajouter un créneau
            </Button>
          </div>
        ) : null}
      </div>
      {creneaux.length > 0 ? (
        <GrilleSemaine
          legende={`Horaire ${niveau ? niveau.name.toLowerCase() : "commun"}`}
          creneaux={creneaux}
          contenu={(creneau) => <BlocSeance titre={creneau.label} />}
          description={(creneau) => creneau.label}
          surOuverture={
            gerable
              ? (creneau) => setOuverture({ genre: "creneau", creneau })
              : undefined
          }
        />
      ) : niveau ? (
        <SansHorairePropre
          key={niveau.id}
          niveau={niveau}
          joursCommuns={joursCommuns}
          gerable={gerable}
          surComposition={composer}
        />
      ) : (
        <EmptyState
          icon={CalendarClock}
          title="Aucune heure de cours n'est définie."
          description="Composez une journée type : elle s'applique aux jours de votre choix, puis se corrige case par case."
          action={
            gerable ? (
              <Button onClick={composer}>Composer une journée</Button>
            ) : undefined
          }
        />
      )}

      <Sheet
        open={ouverture?.genre === "creneau"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        <SheetContent
          titre={edite ? "Modifier le créneau" : "Ajouter un créneau"}
          description={
            niveau ? `Horaire ${niveau.name.toLowerCase()}` : "Horaire commun"
          }
        >
          <FormulaireCreneau
            key={edite?.id ?? "nouveau"}
            creneau={edite}
            niveau={niveau?.id ?? null}
            jour={jours[0] ?? 1}
            surFin={fermer}
          />
        </SheetContent>
      </Sheet>
      <Dialog
        open={ouverture?.genre === "journee"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        <DialogContent size="lg">
          <DialogHeader>
            <DialogTitle>Composer une journée</DialogTitle>
            <DialogDescription>
              Les séances se suivent, avec une récréation si vous en indiquez une.
            </DialogDescription>
          </DialogHeader>
          <FormulaireJournee
            niveau={niveau?.id ?? null}
            surFin={() => {
              toast.success("Horaires enregistrés.");
              fermer();
              void invalider("/timetable");
            }}
          />
        </DialogContent>
      </Dialog>
      <Dialog
        open={ouverture?.genre === "duplication"}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Recopier une journée</DialogTitle>
            <DialogDescription>
              Les créneaux de mêmes horaires gardent leurs cours.
            </DialogDescription>
          </DialogHeader>
          <FormulaireDuplication
            niveau={niveau?.id ?? null}
            jours={jours}
            surFin={fermer}
          />
        </DialogContent>
      </Dialog>
    </>
  );
}

export function Horaires() {
  const { peut } = usePermissions();
  const lecture = useLecture<ListeCreneaux>("/timetable/slots");
  const gerable = peut("academic.timetable_slot.manage");
  return (
    <>
      <SectionPage titre="Heures de cours">
        <EtatLecture
          lecture={lecture}
          titreErreur="Les horaires n'ont pas pu être chargés."
          chargement={
            <SkeletonTable rows={6} label="Chargement des horaires…" />
          }
        >
          {(liste) => <Semaine liste={liste} gerable={gerable} />}
        </EtatLecture>
      </SectionPage>
      <RegleHeures gerable={gerable} />
    </>
  );
}
