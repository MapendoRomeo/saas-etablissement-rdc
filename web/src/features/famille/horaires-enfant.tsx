"use client";

/**
 * Emploi du temps publié de la classe (UX-PAR-04) : la journée en frise, chaque
 * cours à la couleur de sa matière et à la mesure de sa durée. Au téléphone, un
 * jour à la fois, en commençant par aujourd'hui ; à partir de 768 px, toute la
 * semaine, heures alignées d'un jour à l'autre.
 */

import * as React from "react";
import { CalendarDays } from "lucide-react";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { BandeJours } from "@/components/patterns/bande-jours";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SqueletteAplats } from "@/features/famille/ligne";
import { FRAICHEUR, nomDuJour } from "@/features/famille/textes";
import type { Cours, EmploiDuTemps } from "@/features/famille/types";
import { useLecture } from "@/lib/api/requetes";
import { aujourdhui, formatLongDate } from "@/lib/format";
import { cn } from "@/lib/utils";

const jourDeLaSemaine = (date: string) =>
  new Date(`${date}T00:00:00Z`).getUTCDay() || 7;

/** Aujourd'hui s'il y a cours, sinon le prochain jour de classe. */
export function jourInitial(jours: readonly number[], date = aujourdhui()): number {
  const jour = jourDeLaSemaine(date);
  return jours.find((candidat) => candidat >= jour) ?? jours[0] ?? 1;
}

/** Hauteur d'une minute de classe, en pixels. */
const ECHELLE = 1.35;

const minutes = (heure: string) => {
  const [h = 0, m = 0] = heure.split(":").map(Number);
  return h * 60 + m;
};

function CoursDuJour({
  cours,
  precedent,
  bornes,
}: {
  cours: Cours;
  precedent: Cours | undefined;
  bornes: readonly string[];
}) {
  const duree = minutes(cours.end_time) - minutes(cours.start_time);
  // La récréation se voit : un vide à sa mesure entre deux cours.
  const pause = precedent
    ? Math.max(0, minutes(cours.start_time) - minutes(precedent.end_time))
    : 0;
  return (
    <li
      style={
        {
          "--duree": `${duree * ECHELLE}px`,
          "--pause": `${pause * ECHELLE}px`,
          gridRow: `${bornes.indexOf(cours.start_time) + 1} / ${bornes.indexOf(cours.end_time) + 1}`,
        } as React.CSSProperties
      }
      className={cn(
        "flex min-w-0 gap-4 rounded-lg px-4 py-3 max-md:mt-(--pause) max-md:min-h-(--duree) md:flex-col md:gap-0.5 md:px-3 md:py-2.5",
        APLATS[aplatMatiere(cours.subject.name)],
      )}
    >
      <span className="flex w-12 shrink-0 flex-col text-small tabular md:w-auto md:flex-row md:text-caption">
        <span className="font-semibold">{cours.start_time}</span>
        <span className="sr-only"> à </span>
        <span aria-hidden="true" className="hidden whitespace-pre md:inline">
          {" – "}
        </span>
        <span>{cours.end_time}</span>
      </span>
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className="text-headline font-semibold break-words hyphens-auto">
          {cours.subject.name}
        </span>
        <span className="text-small md:text-caption">
          {[cours.room?.name, cours.teacher.display_name]
            .filter(Boolean)
            .join(" · ")}
        </span>
      </span>
    </li>
  );
}

function Semaine({ donnees }: { donnees: EmploiDuTemps }) {
  const { entries } = donnees;
  const jours = [...new Set(entries.map((cours) => cours.day_of_week))].sort(
    (a, b) => a - b,
  );
  const [choisi, setChoisi] = React.useState(() => jourInitial(jours));
  const courant = jourDeLaSemaine(aujourdhui());
  // Toutes les heures de la semaine, une fois chacune : elles donnent aux jours
  // des rangs communs, donc 9 h 10 est à la même hauteur partout.
  const bornes = [
    ...new Set(entries.flatMap((cours) => [cours.start_time, cours.end_time])),
  ].sort();
  const rangs = bornes
    .slice(1)
    .map((fin, index) => {
      const duree = minutes(fin) - minutes(bornes[index]!);
      return `minmax(${Math.round(duree * ECHELLE)}px,auto)`;
    })
    .join(" ");
  return (
    <div className="flex flex-col gap-5">
      <BandeJours
        libelle="Jour"
        jours={jours.map((jour) => ({
          cle: String(jour),
          court: nomDuJour(jour).slice(0, 3),
          libelle: nomDuJour(jour),
          marque: jour === courant,
        }))}
        valeur={String(choisi)}
        surChangement={(valeur) => setChoisi(Number(valeur))}
        className="md:hidden"
      />
      <div
        style={{ "--rangs": `auto ${rangs}` } as React.CSSProperties}
        className="grid gap-x-2 gap-y-1.5 md:auto-cols-fr md:grid-flow-col md:grid-rows-(--rangs)"
      >
        {jours.map((jour) => {
          const duJour = entries
            .filter((cours) => cours.day_of_week === jour)
            .sort((a, b) => a.start_time.localeCompare(b.start_time));
          return (
            <section
              key={jour}
              aria-labelledby={`jour-${jour}`}
              className={cn(
                "min-w-0 md:row-span-full md:grid md:grid-rows-subgrid",
                jour !== choisi && "max-md:hidden",
              )}
            >
              <div className="flex items-baseline gap-2 pb-2.5 md:px-1">
                <h2 id={`jour-${jour}`} className="text-title font-semibold">
                  {nomDuJour(jour)}
                </h2>
                {jour === courant ? (
                  <span className="truncate text-small text-texte-2">
                    aujourd&apos;hui
                  </span>
                ) : null}
              </div>
              <ul className="flex flex-col gap-1.5 md:row-[2/-1] md:grid md:grid-rows-subgrid md:gap-y-1.5">
                {duJour.map((cours, index) => (
                  <CoursDuJour
                    key={cours.id}
                    cours={cours}
                    precedent={duJour[index - 1]}
                    bornes={bornes}
                  />
                ))}
              </ul>
            </section>
          );
        })}
      </div>
      {donnees.published_at ? (
        <p className="text-small text-texte-2">
          Publié par l&apos;école le {formatLongDate(donnees.published_at)}.
        </p>
      ) : null}
    </div>
  );
}

export function HorairesDeLEnfant({ eleveId }: { eleveId: string }) {
  const horaires = useLecture<EmploiDuTemps>(
    `/family/children/${eleveId}/timetable`,
    { fraicheur: FRAICHEUR },
  );
  return (
    <EtatLecture
      lecture={horaires}
      titreErreur="L'emploi du temps n'a pas pu être chargé."
      chargement={
        <SqueletteAplats
          nombre={5}
          className="h-20 md:h-96"
          libelle="Chargement de l'emploi du temps…"
        />
      }
      estVide={({ entries }) => entries.length === 0}
      vide={
        <EmptyState
          icon={CalendarDays}
          title="L'emploi du temps n'est pas encore publié."
          description="Il apparaîtra ici dès que l'école l'aura publié pour la classe."
        />
      }
    >
      {(donnees) => <Semaine donnees={donnees} />}
    </EtatLecture>
  );
}
