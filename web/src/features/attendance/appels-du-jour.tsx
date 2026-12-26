"use client";

/**
 * Ma journée (UX-ATT-01) : par classe, celles à appeler d'abord, puis les appels
 * commencés, puis ceux qui sont validés ; ou cours par cours, dans l'ordre des
 * heures.
 */

import * as React from "react";
import { CalendarCheck, ChevronLeft, ChevronRight } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { DateField } from "@/components/patterns/date-field";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ListeGroupee } from "@/components/patterns/liste-groupee";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { CoursDeLaJournee } from "@/features/attendance/cours-du-jour";
import { decaler } from "@/features/attendance/libelles";
import {
  BilanDuJour,
  LigneAppel,
  useOuvrirFeuille,
  type TypeSeance,
} from "@/features/attendance/ligne-appel";
import { useParametresUrl } from "@/features/attendance/parametres-url";
import type {
  ClasseDuJour,
  Journee,
  JourneeDeCours,
  ResumeFeuille,
} from "@/features/attendance/types";
import { useLecture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";

type MomentDeClasse = "journee" | "morning" | "afternoon";

const MOMENTS: { valeur: MomentDeClasse | "cours"; libelle: string }[] = [
  { valeur: "journee", libelle: "Journée" },
  { valeur: "morning", libelle: "Matin" },
  { valeur: "afternoon", libelle: "Après-midi" },
  { valeur: "cours", libelle: "Cours" },
];

function feuilleDuMoment(
  classe: ClasseDuJour,
  moment: MomentDeClasse,
): ResumeFeuille | null {
  if (moment === "journee") return classe.session;
  return classe.sessions.find((seance) => seance.half_day === moment) ?? null;
}

const typeSeance = (moment: MomentDeClasse): TypeSeance =>
  moment === "journee"
    ? { session_type: "daily" }
    : { session_type: "half_day", half_day: moment };

export function AppelsDuJour() {
  const { lire, modifier } = useParametresUrl();
  const demande = lire("moment");
  const moment =
    MOMENTS.find(({ valeur }) => valeur === demande)?.valeur ?? "journee";
  const parCours = moment === "cours";
  const options = {
    parametres: { date: lire("date") },
    garderPrecedent: true,
  };
  const classes = useLecture<Journee>(
    parCours ? null : "/attendance/today",
    options,
  );
  const cours = useLecture<JourneeDeCours>(
    parCours ? "/attendance/lessons" : null,
    options,
  );
  const affichee = parCours ? cours.data : classes.data;
  // Avant la première réponse, l'adresse et l'heure de Kinshasa suffisent.
  const today = affichee?.today ?? aujourdhui();
  const date = affichee?.date ?? (lire("date") || today);
  const changerDate = (nouvelle: string) =>
    modifier({ date: nouvelle === today ? null : nouvelle, slot_id: null });
  const etat = {
    titreErreur: "Les appels du jour n'ont pas pu être chargés.",
    chargement: (
      <SkeletonTable rows={6} columns={2} label="Chargement des appels…" />
    ),
  };

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="secondary"
          size="icone"
          aria-label="Jour précédent"
          onClick={() => changerDate(decaler(date, -1))}
        >
          <ChevronLeft aria-hidden="true" className="size-4.5" />
        </Button>
        <DateField
          aria-label="Date de l'appel"
          className="w-40"
          value={date}
          max={today}
          onChange={({ target }) => {
            // Une année en cours de frappe (« 0002 ») n'est pas une date.
            if (target.value >= "2000-01-01") changerDate(target.value);
          }}
        />
        <Button
          variant="secondary"
          size="icone"
          aria-label="Jour suivant"
          disabled={date >= today}
          onClick={() => changerDate(decaler(date, 1))}
        >
          <ChevronRight aria-hidden="true" className="size-4.5" />
        </Button>
        {date !== today ? (
          <Button variant="ghost" onClick={() => changerDate(today)}>
            Aujourd&apos;hui
          </Button>
        ) : null}
        <ChoixSegmente
          libelle="Moment de l'appel"
          segments={MOMENTS}
          valeur={moment}
          surChangement={(valeur) =>
            modifier({
              moment: valeur === "journee" ? null : valeur,
              slot_id: null,
            })
          }
          className="md:ml-auto"
        />
      </div>
      {parCours ? (
        <EtatLecture lecture={cours} {...etat}>
          {(journee) => (
            <CoursDeLaJournee
              journee={journee}
              actualisation={cours.isFetching}
            />
          )}
        </EtatLecture>
      ) : (
        <EtatLecture lecture={classes} {...etat}>
          {(journee) => (
            <ClassesDeLaJournee
              journee={journee}
              moment={moment}
              actualisation={classes.isFetching}
            />
          )}
        </EtatLecture>
      )}
    </div>
  );
}

function ClassesDeLaJournee({
  journee: { date, classes },
  moment,
  actualisation,
}: {
  journee: Journee;
  moment: MomentDeClasse;
  actualisation: boolean;
}) {
  const { lire, modifier } = useParametresUrl();
  const { ouvrir, ouverture } = useOuvrirFeuille();
  const classeDemandee = lire("class_id");
  const retenues = classeDemandee
    ? classes.filter((classe) => classe.class.id === classeDemandee)
    : classes;
  const lignes = retenues.map((classe) => ({
    classe,
    feuille: feuilleDuMoment(classe, moment),
  }));
  const sansFeuille = lignes.filter(({ feuille }) => feuille === null);
  const aFaire = sansFeuille.filter(({ classe }) => classe.student_count > 0);
  // Rien à appeler : ces classes ne comptent ni comme faites, ni à faire.
  const sansEleve = sansFeuille.filter(
    ({ classe }) => classe.student_count === 0,
  );
  const enCours = lignes.filter(({ feuille }) => feuille?.status === "open");
  const faits = lignes.filter(
    ({ feuille }) => feuille !== null && feuille.status !== "open",
  );

  return (
    <div className="flex flex-col gap-7">
      <BilanDuJour
        date={date}
        faits={faits.length}
        attendus={lignes.length - sansEleve.length}
        actualisation={actualisation}
      />

      {ouvrir.error ? (
        <AlerteErreur
          titre={ouvrir.error.message}
          requestId={ouvrir.error.requestId}
        />
      ) : null}
      {classeDemandee && retenues.length < classes.length ? (
        <Button
          variant="ghost"
          className="self-start"
          onClick={() => modifier({ class_id: null })}
        >
          Voir toutes mes classes
        </Button>
      ) : null}

      {retenues.length === 0 ? (
        <EmptyState
          icon={CalendarCheck}
          title="Aucune classe à appeler."
          description="Vous verrez ici les classes où vous enseignez ou dont vous êtes responsable. Si une classe manque, demandez à la direction de vérifier votre affectation."
        />
      ) : null}

      {[
        { titre: "À faire", contenu: aFaire },
        { titre: "En cours", contenu: enCours },
        { titre: "Validés", contenu: faits },
      ].map(({ titre, contenu }) =>
        contenu.length > 0 ? (
          <ListeGroupee key={titre} titre={titre}>
            {contenu.map(({ classe, feuille }, rang) => (
              <LigneAppel
                key={classe.class.id}
                nom={classe.class.display_name}
                effectif={classe.student_count}
                feuille={feuille}
                geste={
                  classe.can_record ? (
                    <Button
                      // Un seul bouton plein : la première classe à appeler.
                      variant={rang === 0 ? "primary" : "secondary"}
                      loading={
                        ouverture &&
                        ouvrir.variables?.class_id === classe.class.id
                      }
                      loadingText="Ouverture…"
                      disabled={ouverture}
                      aria-label={`Faire l'appel de ${classe.class.display_name}`}
                      onClick={() =>
                        ouvrir.mutate({
                          class_id: classe.class.id,
                          date,
                          ...typeSeance(moment),
                        })
                      }
                    >
                      Faire l&apos;appel
                    </Button>
                  ) : null
                }
              />
            ))}
          </ListeGroupee>
        ) : null,
      )}

      {sansEleve.length > 0 ? (
        <p className="text-small text-texte-2">
          Aucun élève inscrit à cette date :{" "}
          {sansEleve.map(({ classe }) => classe.class.display_name).join(", ")}.
        </p>
      ) : null}
    </div>
  );
}
