"use client";

/**
 * L'appel par cours (FR-ATT-001) : la journée heure par heure. L'heure en cours
 * est à l'encre, comme à l'emploi du temps ; un enseignant voit d'abord ses cours.
 * L'appel d'un cours revient à son enseignant, au titulaire de la classe ou à la
 * surveillance : `can_record` le dit, l'API le vérifie.
 */

import * as React from "react";
import Link from "next/link";
import { CalendarDays } from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { Button } from "@/components/ui/button";
import { nommerHeure, pluriel } from "@/features/attendance/libelles";
import {
  BilanDuJour,
  LigneAppel,
  useOuvrirFeuille,
} from "@/features/attendance/ligne-appel";
import { useParametresUrl } from "@/features/attendance/parametres-url";
import type {
  CoursDuJour,
  JourneeDeCours,
  RefClasse,
} from "@/features/attendance/types";
import { useMaintenant } from "@/features/timetable/maintenant";
import { plageEnCours } from "@/features/timetable/semaine";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

const LIEN_EMPLOI_DU_TEMPS = "/scolarite/emploi-du-temps";
const cleDe = ({ class: classe, slot }: CoursDuJour) => `${classe.id}-${slot.id}`;
const matiereDe = ({ subject }: CoursDuJour) => subject?.name ?? "Cours";

/** Les cours d'une même heure ensemble ; l'API les donne déjà dans l'ordre. */
function parHeure(cours: readonly CoursDuJour[]): CoursDuJour[][] {
  const heures = new Map<string, CoursDuJour[]>();
  for (const seance of cours) {
    const cle = nommerHeure(seance.slot);
    heures.set(cle, [...(heures.get(cle) ?? []), seance]);
  }
  return [...heures.values()];
}

/** « 1re A, 1re B et 4 autres ». */
function enumerer(classes: readonly RefClasse[]): string {
  const noms = classes.slice(0, 5).map(({ display_name }) => display_name);
  const reste = classes.length - noms.length;
  return `${noms.join(", ")}${reste > 0 ? ` et ${pluriel(reste, "autre", "autres")}` : ""}`;
}

function Heure({
  titre,
  enCours,
  children,
}: {
  titre: string;
  enCours: boolean;
  children: React.ReactNode;
}) {
  const id = React.useId();
  return (
    <section aria-labelledby={id} className="flex flex-col">
      <h2
        id={id}
        className="flex flex-wrap items-center gap-x-3 gap-y-1 pb-2 text-title font-semibold tabular"
      >
        <span
          className={cn(
            enCours && "rounded-full bg-encre px-4 py-1 text-sur-encre",
          )}
        >
          {titre}
        </span>
        {enCours ? <span className="text-small">En ce moment</span> : null}
      </h2>
      <ul className="flex flex-col">{children}</ul>
    </section>
  );
}

export function CoursDeLaJournee({
  journee,
  actualisation,
}: {
  journee: JourneeDeCours;
  actualisation: boolean;
}) {
  const { lire, modifier } = useParametresUrl();
  const { peut } = usePermissions();
  const { minutes } = useMaintenant();
  const { ouvrir, ouverture } = useOuvrirFeuille();
  const { date, today, items, classes_without_timetable: sansEmploi } = journee;
  const planifie = peut("timetable.manage") || peut("timetable.publish");

  // Un lien de l'accueil vise un cours ; s'il a changé d'heure, on montre tout.
  const [classe, creneau] = [lire("class_id"), lire("slot_id")];
  const vises = items.filter(
    ({ class: { id }, slot }) =>
      (!classe || id === classe) && (!creneau || slot.id === creneau),
  );
  const cible = vises.length > 0 && vises.length < items.length;
  const miens = items.filter(({ mine }) => mine);
  const tous = miens.length === 0 || lire("tous") !== "";
  const retenus = cible ? vises : tous ? items : miens;

  const attendus = retenus.filter(
    ({ student_count, session }) => student_count > 0 || session !== null,
  );
  // Rien à appeler : ces cours ne comptent ni comme faits, ni à faire.
  const sansEleve = [
    ...new Set(
      retenus
        .filter((cours) => !attendus.includes(cours))
        .map((cours) => cours.class.display_name),
    ),
  ];
  const faits = attendus.filter(
    ({ session }) => session !== null && session.status !== "open",
  );
  const enCeMoment = ({ slot }: CoursDuJour) =>
    date === today &&
    plageEnCours({ debut: slot.start_time, fin: slot.end_time }, minutes);
  const aFaire = attendus.filter(
    ({ session, can_record }) => session === null && can_record,
  );
  // Un seul bouton plein : le cours du moment, sinon le premier oublié.
  const principal = aFaire.find(enCeMoment) ?? aFaire[0];

  return (
    <div className="flex flex-col gap-7">
      <BilanDuJour
        date={date}
        faits={faits.length}
        attendus={attendus.length}
        actualisation={actualisation}
      />
      {ouvrir.error ? (
        <AlerteErreur
          titre={ouvrir.error.message}
          requestId={ouvrir.error.requestId}
        />
      ) : null}

      {cible ? (
        <Button
          variant="ghost"
          className="self-start"
          onClick={() => modifier({ class_id: null, slot_id: null })}
        >
          Voir les autres cours de la journée
        </Button>
      ) : miens.length > 0 && miens.length < items.length ? (
        <Button
          variant="ghost"
          className="self-start"
          onClick={() => modifier({ tous: tous ? null : "1" })}
        >
          {tous
            ? "Voir seulement mes cours"
            : `Voir ${pluriel(items.length - miens.length, "autre cours", "autres cours")} de mes classes`}
        </Button>
      ) : null}

      {items.length > 0 ? null : sansEmploi.length > 0 ? (
        <EmptyState
          icon={CalendarDays}
          title="Aucun emploi du temps n'est publié."
          description={
            planifie
              ? "L'appel par cours suit l'emploi du temps des classes. Publiez-le, et chaque heure apparaîtra ici."
              : "L'appel par cours suit l'emploi du temps des classes. Demandez à la direction de le publier ; en attendant, l'appel de la journée reste ouvert."
          }
          action={
            planifie ? (
              <Button asChild>
                <Link href={LIEN_EMPLOI_DU_TEMPS}>Ouvrir l&apos;emploi du temps</Link>
              </Button>
            ) : (
              <Button
                variant="secondary"
                onClick={() => modifier({ moment: null })}
              >
                Voir l&apos;appel de la journée
              </Button>
            )
          }
        />
      ) : (
        <EmptyState
          icon={CalendarDays}
          title="Aucun cours ce jour-là."
          description="L'emploi du temps n'en prévoit pas pour vos classes. Choisissez un autre jour, ou l'appel de la journée."
        />
      )}

      {parHeure(attendus).map((cours) => {
        const { slot } = cours[0]!;
        const titre = nommerHeure(slot);
        return (
          <Heure key={titre} titre={titre} enCours={enCeMoment(cours[0]!)}>
            {cours.map((seance) => {
              const cle = cleDe(seance);
              const matiere = matiereDe(seance);
              const nom = seance.class.display_name;
              return (
                <LigneAppel
                  key={cle}
                  nom={nom}
                  precision={[
                    matiere,
                    seance.mine
                      ? seance.replaces &&
                        `Remplace ${seance.replaces.display_name}`
                      : seance.teacher?.display_name,
                    seance.room?.name,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                  complement={`${matiere}, ${slot.start_time}`}
                  effectif={seance.student_count}
                  feuille={seance.session}
                  geste={
                    seance.can_record ? (
                      <Button
                        variant={seance === principal ? "primary" : "secondary"}
                        loading={
                          ouverture &&
                          ouvrir.variables?.session_type === "course" &&
                          `${ouvrir.variables.class_id}-${ouvrir.variables.slot_id}` === cle
                        }
                        loadingText="Ouverture…"
                        disabled={ouverture}
                        aria-label={`Faire l'appel de ${nom}, ${matiere}, ${slot.start_time}`}
                        onClick={() =>
                          ouvrir.mutate({
                            class_id: seance.class.id,
                            date,
                            session_type: "course",
                            slot_id: slot.id,
                          })
                        }
                      >
                        Faire l&apos;appel
                      </Button>
                    ) : (
                      // Le cours d'un collègue se lit, il ne s'appelle pas.
                      <span className="text-texte-2">Pas encore fait</span>
                    )
                  }
                />
              );
            })}
          </Heure>
        );
      })}

      {sansEleve.length > 0 ? (
        <p className="text-small text-texte-2">
          Aucun élève inscrit à cette date : {sansEleve.join(", ")}.
        </p>
      ) : null}
      {items.length > 0 && sansEmploi.length > 0 ? (
        <p className="text-small text-texte-2">
          Sans emploi du temps publié, donc sans cours ici : {enumerer(sansEmploi)}.{" "}
          {planifie ? (
            <Link
              href={LIEN_EMPLOI_DU_TEMPS}
              className="text-action underline-offset-4 hover:underline"
            >
              Ouvrir l&apos;emploi du temps
            </Link>
          ) : null}
        </p>
      ) : null}
    </div>
  );
}
