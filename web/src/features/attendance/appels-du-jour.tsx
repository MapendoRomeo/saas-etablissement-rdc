"use client";

/**
 * Ma journée (UX-ATT-01) : les classes à appeler d'abord, puis les appels
 * commencés, puis ceux qui sont validés.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useQueryClient } from "@tanstack/react-query";
import {
  CalendarCheck,
  ChevronLeft,
  ChevronRight,
  Clock,
  Lock,
} from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { Registre } from "@/components/patterns/avancement";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { DateField } from "@/components/patterns/date-field";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ListeGroupee } from "@/components/patterns/liste-groupee";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  dUnTenant,
  decaler,
  jourLong,
  pluriel,
  resumer,
} from "@/features/attendance/libelles";
import { useParametresUrl } from "@/features/attendance/parametres-url";
import {
  RegistreClasse,
  casesDepuisTotaux,
  type CaseRegistre,
} from "@/features/attendance/registre";
import type {
  ClasseDuJour,
  Feuille,
  Journee,
  ResumeFeuille,
} from "@/features/attendance/types";
import { cleLecture, useEcriture, useLecture } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";

type Moment = "journee" | "morning" | "afternoon";

const MOMENTS: { valeur: Moment; libelle: string }[] = [
  { valeur: "journee", libelle: "Journée" },
  { valeur: "morning", libelle: "Matin" },
  { valeur: "afternoon", libelle: "Après-midi" },
];

export const lienFeuille = (id: string) => `/scolarite/presences/${id}`;

function feuilleDuMoment(
  classe: ClasseDuJour,
  moment: Moment,
): ResumeFeuille | null {
  if (moment === "journee") return classe.session;
  return classe.sessions.find((seance) => seance.half_day === moment) ?? null;
}

type TypeSeance =
  | { session_type: "daily" }
  | { session_type: "half_day"; half_day: "morning" | "afternoon" };
type Ouverture = TypeSeance & { class_id: string; date: string };

const typeSeance = (moment: Moment): TypeSeance =>
  moment === "journee"
    ? { session_type: "daily" }
    : { session_type: "half_day", half_day: moment };

/**
 * Une classe et son registre : hachuré tant qu'il reste des élèves à appeler,
 * plein ensuite. Toute la ligne ouvre la feuille quand elle existe.
 */
function LigneClasse({
  nom,
  detail,
  cases,
  href,
  children,
}: {
  nom: string;
  detail: React.ReactNode;
  cases: readonly CaseRegistre[];
  href?: string;
  /** À droite : le geste ou l'état. */
  children?: React.ReactNode;
}) {
  return (
    <li
      className={cn(
        "relative -mx-3 grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-3 rounded-lg px-3 py-3.5 md:grid-cols-[minmax(0,15rem)_minmax(0,1fr)_10rem] md:gap-x-8 xl:grid-cols-[minmax(0,20rem)_minmax(0,1fr)_10rem]",
        href && "transition-colors hover:bg-survol",
      )}
    >
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="text-headline font-semibold break-words text-texte-1">
          {href ? (
            <Link
              href={href}
              className="after:absolute after:inset-0 after:rounded-lg"
            >
              {nom}
            </Link>
          ) : (
            nom
          )}
        </span>
        <span className="text-small text-texte-2">{detail}</span>
      </div>
      <RegistreClasse
        cases={cases}
        className="max-md:order-last max-md:col-span-2 md:max-w-xl"
      />
      <div className="flex items-center justify-end gap-2 text-small">
        {children}
      </div>
    </li>
  );
}

const SANS_TOTAL = { present: 0, late: 0, absent: 0, justified: 0 };

export function AppelsDuJour() {
  const { lire, modifier } = useParametresUrl();
  const router = useRouter();
  const client = useQueryClient();
  const [enRoute, naviguer] = React.useTransition();
  const demande = lire("moment");
  const moment: Moment =
    demande === "morning" || demande === "afternoon" ? demande : "journee";
  const classeDemandee = lire("class_id");
  const lecture = useLecture<Journee>("/attendance/today", {
    parametres: { date: lire("date") },
    garderPrecedent: true,
  });
  const ouvrir = useEcriture<Ouverture, Feuille>({
    chemin: "/attendance/sessions",
    apresSucces: (feuille) => {
      // La liste sera relue au retour. La réordonner pendant l'ouverture ferait
      // glisser sous le doigt le bouton d'une autre classe.
      void client.invalidateQueries({
        queryKey: cleLecture("/attendance/today"),
        refetchType: "none",
      });
      naviguer(() => router.push(lienFeuille(feuille.id)));
    },
  });
  const ouverture = ouvrir.isPending || enRoute;

  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les appels du jour n'ont pas pu être chargés."
      chargement={
        <SkeletonTable rows={6} columns={2} label="Chargement des appels…" />
      }
    >
      {({ date, today, classes }) => {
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
        const attendus = lignes.length - sansEleve.length;
        const enCours = lignes.filter(({ feuille }) => feuille?.status === "open");
        const faits = lignes.filter(
          ({ feuille }) => feuille !== null && feuille.status !== "open",
        );
        const changerDate = (nouvelle: string) =>
          modifier({ date: nouvelle === today ? null : nouvelle });

        return (
          <div className="flex flex-col gap-7">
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
                    modifier({ moment: valeur === "journee" ? null : valeur })
                  }
                  className="md:ml-auto"
                />
              </div>
              {/* La journée d'un regard : une case par classe. */}
              <div className="flex flex-wrap items-center justify-between gap-x-10 gap-y-4 rounded-xl bg-menthe p-5 text-encre-menthe md:p-6">
                <p
                  role="status"
                  className="text-title font-semibold text-balance first-letter:uppercase"
                >
                  {jourLong(date)}
                  {attendus > 0
                    ? ` · ${dUnTenant(`${pluriel(faits.length, "appel validé", "appels validés")} sur ${attendus}`)}`
                    : ""}
                  {lecture.isFetching ? " · mise à jour…" : ""}
                </p>
                {attendus > 0 ? (
                  <Registre
                    fait={faits.length}
                    total={attendus}
                    libelle={`${faits.length} sur ${attendus}`}
                    className="gap-1.5 *:size-6 *:rounded-sm"
                  />
                ) : null}
              </div>
            </div>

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

            {aFaire.length > 0 ? (
              <ListeGroupee titre="À faire">
                {aFaire.map(({ classe }, rang) => (
                  <LigneClasse
                    key={classe.class.id}
                    nom={classe.class.display_name}
                    detail={pluriel(classe.student_count, "élève", "élèves")}
                    cases={casesDepuisTotaux(classe.student_count, SANS_TOTAL)}
                  >
                    {classe.can_record ? (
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
                    ) : null}
                  </LigneClasse>
                ))}
              </ListeGroupee>
            ) : null}

            {enCours.length > 0 ? (
              <ListeGroupee titre="En cours">
                {enCours.map(({ classe, feuille }) => {
                  const saisis = feuille!.present + feuille!.absent + feuille!.late;
                  const manquants = Math.max(0, classe.student_count - saisis);
                  return (
                    <LigneClasse
                      key={classe.class.id}
                      nom={classe.class.display_name}
                      detail={pluriel(classe.student_count, "élève", "élèves")}
                      cases={casesDepuisTotaux(classe.student_count, feuille!)}
                      href={lienFeuille(feuille!.id)}
                    >
                      <Statut ton="warning" icone={Clock}>
                        {manquants > 0 ? `${manquants} sans statut` : "À valider"}
                      </Statut>
                    </LigneClasse>
                  );
                })}
              </ListeGroupee>
            ) : null}

            {sansEleve.length > 0 ? (
              <p className="order-last text-small text-texte-2">
                Aucun élève inscrit à cette date :{" "}
                {sansEleve
                  .map(({ classe }) => classe.class.display_name)
                  .join(", ")}
                .
              </p>
            ) : null}

            {faits.length > 0 ? (
              <ListeGroupee titre="Validés">
                {faits.map(({ classe, feuille }) => {
                  const { present, late, absent } = feuille!;
                  return (
                    <LigneClasse
                      key={classe.class.id}
                      nom={classe.class.display_name}
                      detail={resumer(feuille!)}
                      // L'effectif a pu changer depuis : on montre l'appel fait.
                      cases={casesDepuisTotaux(present + late + absent, feuille!)}
                      href={lienFeuille(feuille!.id)}
                    >
                      {feuille!.status === "locked" ? (
                        <span className="inline-flex items-center gap-1.5 text-texte-2">
                          <Lock
                            aria-hidden="true"
                            strokeWidth={1.75}
                            className="size-4"
                          />
                          Verrouillé
                        </span>
                      ) : null}
                      <ChevronRight
                        aria-hidden="true"
                        className="size-4 text-texte-3"
                      />
                    </LigneClasse>
                  );
                })}
              </ListeGroupee>
            ) : null}
          </div>
        );
      }}
    </EtatLecture>
  );
}
