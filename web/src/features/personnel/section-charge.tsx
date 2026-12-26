"use client";

/**
 * Cours, classes et charge horaire d'un enseignant (US-08-06) : heures confiées,
 * comparées au contrat et à l'emploi du temps (FR-TCH-006), et ses remplacements.
 */

import * as React from "react";
import Link from "next/link";
import {
  CalendarClock,
  CircleSlash,
  TriangleAlert,
  UsersRound,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { Avancement } from "@/components/patterns/avancement";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { SOUS_LE_NOM, Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { NomMatiere } from "@/features/academic/couleurs";
import {
  DialogueCorrection,
  type AffectationCorrigee,
} from "@/features/personnel/dialogue-affectation";
import {
  DialogueRemplacement,
  type ObjetConfie,
} from "@/features/personnel/dialogue-remplacement";
import { HistoriqueEnseignant } from "@/features/personnel/historique-enseignant";
import { heures, periode, pluriel } from "@/features/personnel/libelles";
import {
  ArretRemplacement,
  datesDuRemplacement,
  objetDuRemplacement,
} from "@/features/personnel/remplacements";
import type { Charge, Remplacement } from "@/features/personnel/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDecimal } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";

type Retrait = {
  genre: "courses" | "homeroom";
  id: string;
  /** « Mathématiques en 1re A » */
  libelle: string;
};

type Cours = Charge["courses"][number];

/** Heures confiées et heures placées ne disent pas la même chose. */
const ecartHoraire = ({ weekly_hours, planned_hours, status }: Cours) =>
  status === "active" &&
  weekly_hours !== null &&
  planned_hours !== null &&
  Number(weekly_hours) !== Number(planned_hours);

/** Ce qu'on peut confier à un remplaçant : ses classes, puis ses cours. */
export function objetsConfies({ courses, homerooms }: Charge): ObjetConfie[] {
  return [
    ...homerooms
      .filter(({ status }) => status === "active")
      .map((titulariat): ObjetConfie => ({
        id: titulariat.class.id,
        genre: "titulariat",
        libelle: `Titulaire de ${titulariat.class.display_name}`,
      })),
    ...courses
      .filter(({ status }) => status !== "planned")
      .map((cours): ObjetConfie => ({
        id: cours.class_subject_id,
        genre: "cours",
        libelle: `${cours.subject.name}, ${cours.class.display_name}`,
      })),
  ];
}

/** Remplacements en cours et à venir, dans les deux sens. */
export function ListeRemplacements({
  remplacements,
  surArret,
}: {
  remplacements: Charge["replacements"];
  surArret?: (remplacement: Remplacement) => void;
}) {
  if (remplacements.length === 0) return null;
  return (
    <ul className="flex flex-col" aria-label="Remplacements">
      {remplacements.map((remplacement) => (
        <li
          key={remplacement.id}
          className="flex min-h-11 items-center justify-between gap-3 border-b border-separateur py-2 text-small last:border-b-0"
        >
          <span className="flex min-w-0 flex-col gap-0.5">
            <Statut
              ton="info"
              icone={UsersRound}
              className="whitespace-normal"
            >
              {remplacement.role === "substitute"
                ? `Remplace ${remplacement.replaced.display_name}`
                : `Remplacé par ${remplacement.substitute.display_name}`}{" "}
              {datesDuRemplacement(remplacement)}
            </Statut>
            <span className="text-texte-2">
              {objetDuRemplacement(remplacement)}
            </span>
          </span>
          {surArret ? (
            <Button
              variant="ghost"
              aria-label={`${remplacement.state === "current" ? "Arrêter" : "Annuler"} le remplacement : ${objetDuRemplacement(remplacement)}`}
              onClick={() => surArret(remplacement)}
            >
              {remplacement.state === "current" ? "Arrêter" : "Annuler"}
            </Button>
          ) : null}
        </li>
      ))}
    </ul>
  );
}

export function Bilan({ charge }: { charge: Charge }) {
  const { assigned_hours, contract_hours, balance, planned_hours } = charge;
  const manque =
    Number(charge.planned_expected_hours ?? 0) - Number(planned_hours ?? 0);
  const ecart = Math.abs(Number(charge.difference_hours ?? 0));
  const comparaison = {
    unknown: charge.has_contract
      ? "Le contrat ne précise pas d'heures."
      : "Aucun contrat en vigueur à comparer.",
    balanced: "Conforme au contrat.",
    under: `${formatDecimal(ecart, 1)} h de moins que le contrat.`,
    over: `${formatDecimal(ecart, 1)} h de plus que le contrat.`,
  }[balance];
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-structure p-5 text-small">
      <div className="flex flex-wrap items-baseline gap-x-3">
        <span className="text-display font-semibold tabular">
          {heures(assigned_hours)}
        </span>
        <span className="text-texte-2">
          confiées par semaine
          {contract_hours !== null
            ? `, ${heures(contract_hours)} au contrat`
            : ""}
        </span>
      </div>
      {contract_hours !== null ? (
        <Avancement
          fait={Number(assigned_hours)}
          total={Number(contract_hours)}
          libelle={`${heures(assigned_hours)} sur ${heures(contract_hours)}`}
          className="text-action"
        />
      ) : null}
      {balance === "over" ? (
        <Statut ton="warning" icone={TriangleAlert}>
          {comparaison}
        </Statut>
      ) : (
        <span className="text-texte-2">{comparaison}</span>
      )}
      {planned_hours === null ? null : manque === 0 ? (
        <span className="text-texte-2">
          {heures(planned_hours)} à l&apos;emploi du temps, comme prévu.
        </span>
      ) : (
        <Statut
          ton="warning"
          icone={TriangleAlert}
          className="whitespace-normal"
        >
          {heures(planned_hours)} à l&apos;emploi du temps sur{" "}
          {heures(charge.planned_expected_hours)} attendues.
        </Statut>
      )}
    </div>
  );
}

export function SectionCharge({
  enseignant,
  nom,
}: {
  enseignant: string;
  nom: string;
}) {
  const { peut } = usePermissions();
  const { annee, lectureSeule } = useAnnee();
  const modifiable = peut("assignment.manage") && !lectureSeule;
  const lecture = useLecture<Charge>(
    annee ? `/staff/teachers/${enseignant}/workload` : null,
    { parametres: { year_id: annee?.id } },
  );
  const [retrait, setRetrait] = React.useState<Retrait | null>(null);
  /** Objets cochés à l'ouverture ; `null` : dialogue fermé. */
  const [absence, setAbsence] = React.useState<readonly string[] | null>(null);
  const [arret, setArret] = React.useState<Remplacement | null>(null);
  const [correction, setCorrection] =
    React.useState<AffectationCorrigee | null>(null);
  const [historique, setHistorique] = React.useState(false);
  const objets = lecture.data ? objetsConfies(lecture.data) : [];
  const terminer = useEcriture<Retrait>({
    chemin: ({ genre, id }) => `/staff/assignments/${genre}/${id}/end`,
    corps: () => ({}),
    invalide: ["/staff", "/academics/classes"],
    succes: "Affectation terminée. L'historique est conservé.",
    apresSucces: () => setRetrait(null),
  });

  return (
    <SectionPage
      titre="Affectations et charge"
      aide={annee ? `Année ${annee.name}` : undefined}
      actions={
        <>
          <Button variant="ghost" onClick={() => setHistorique(true)}>
            Historique
          </Button>
          {modifiable && objets.length > 0 ? (
            <Button
              variant="secondary"
              onClick={() => setAbsence(objets.map(({ id }) => id))}
            >
              Remplacer pour une période
            </Button>
          ) : null}
          {modifiable ? (
            <Button asChild variant="secondary">
              <Link href="/personnel/affectations">Affecter des cours</Link>
            </Button>
          ) : null}
        </>
      }
    >
      {!annee ? (
        <p className="text-small text-texte-2">
          Aucune année scolaire n&apos;est active : les affectations
          s&apos;afficheront dès son ouverture.
        </p>
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="La charge n'a pas pu être chargée."
          chargement={<SkeletonTable rows={3} columns={4} />}
        >
          {(charge) => (
            <div className="flex flex-col gap-4">
              <Bilan charge={charge} />
              {charge.alerts.length > 0 ? (
                <Alerte ton="attention" titre="À vérifier">
                  <ul className="flex list-disc flex-col gap-1 pl-5">
                    {charge.alerts.map((alerte, index) => (
                      <li key={index}>{alerte.message}</li>
                    ))}
                  </ul>
                </Alerte>
              ) : null}
              <ListeRemplacements
                remplacements={charge.replacements}
                surArret={modifiable ? setArret : undefined}
              />
              {charge.homerooms.length > 0 ? (
                <ul className="flex flex-col" aria-label="Classes titulaires">
                  {charge.homerooms.map((titulariat) => (
                    <li
                      key={titulariat.assignment_id}
                      className="flex min-h-11 items-center justify-between gap-3 border-b border-separateur text-small last:border-b-0"
                    >
                      <span>
                        Titulaire de{" "}
                        <span className="font-medium">
                          {titulariat.class.display_name}
                        </span>{" "}
                        <span className="text-texte-2">
                          {periode(
                            titulariat.start_date,
                            titulariat.end_date,
                          ).toLowerCase()}
                        </span>
                      </span>
                      <MenuActions
                        libelle={`Actions pour la classe ${titulariat.class.display_name}`}
                        actions={[
                          modifiable &&
                            titulariat.status === "active" && {
                              libelle: "Remplacer pour une période",
                              surChoix: () => setAbsence([titulariat.class.id]),
                            },
                          modifiable && {
                            libelle: "Date de fin",
                            surChoix: () =>
                              setCorrection({
                                id: titulariat.assignment_id,
                                genre: "homeroom",
                                libelle: `Titulaire de ${titulariat.class.display_name}`,
                                enseignant: nom,
                                duCours: null,
                                heures: null,
                                debut: titulariat.start_date,
                                fin: titulariat.end_date,
                                version: titulariat.version,
                              }),
                          },
                          modifiable && {
                            libelle: "Mettre fin au titulariat",
                            destructive: true,
                            surChoix: () =>
                              setRetrait({
                                genre: "homeroom",
                                id: titulariat.assignment_id,
                                libelle: `le titulariat de ${titulariat.class.display_name}`,
                              }),
                          },
                        ]}
                      />
                    </li>
                  ))}
                </ul>
              ) : null}
              {charge.courses.length > 0 ? (
                <Tableau
                  legende={`Cours confiés à ${nom}`}
                  className={SOUS_LE_NOM}
                  lignes={charge.courses}
                  cle={(cours) => cours.assignment_id}
                  colonnes={[
                    {
                      cle: "subject",
                      titre: "Matière",
                      rendu: (cours) => <NomMatiere nom={cours.subject.name} />,
                    },
                    {
                      cle: "class",
                      titre: "Classe",
                      rendu: (cours) => cours.class.display_name,
                    },
                    {
                      cle: "start_date",
                      titre: "Dates",
                      secondaire: true,
                      mobile: "masquee",
                      rendu: (cours) =>
                        cours.status === "suspended" ? (
                          <Statut ton="warning" icone={CircleSlash}>
                            Suspendu
                          </Statut>
                        ) : cours.status === "planned" ? (
                          <Statut ton="info" icone={CalendarClock}>
                            À partir du {formatDate(cours.start_date)}
                          </Statut>
                        ) : (
                          periode(cours.start_date, cours.end_date)
                        ),
                    },
                    {
                      cle: "planned_hours",
                      titre: "Emploi du temps",
                      alignement: "droite",
                      rendu: (cours) =>
                        ecartHoraire(cours) ? (
                          <Statut ton="warning" icone={TriangleAlert}>
                            {heures(cours.planned_hours)}
                          </Statut>
                        ) : (
                          heures(cours.planned_hours)
                        ),
                    },
                    {
                      cle: "weekly_hours",
                      titre: "Confiées",
                      alignement: "droite",
                      mobile: "valeur",
                      rendu: (cours) => heures(cours.weekly_hours),
                    },
                  ]}
                  actions={
                    modifiable
                      ? (cours) => (
                          <MenuActions
                            libelle={`Actions pour ${cours.subject.name}, ${cours.class.display_name}`}
                            actions={[
                              cours.status !== "planned" && {
                                libelle: "Remplacer pour une période",
                                surChoix: () =>
                                  setAbsence([cours.class_subject_id]),
                              },
                              cours.status !== "suspended" && {
                                libelle: "Heures et dates",
                                surChoix: () =>
                                  setCorrection({
                                    id: cours.assignment_id,
                                    genre: "courses",
                                    libelle: `${cours.subject.name} en ${cours.class.display_name}`,
                                    enseignant: nom,
                                    duCours: cours.own_weekly_hours
                                      ? null
                                      : cours.weekly_hours,
                                    heures: cours.own_weekly_hours,
                                    debut: cours.start_date,
                                    fin: cours.end_date,
                                    version: cours.version,
                                  }),
                              },
                              {
                                libelle: "Retirer ce cours",
                                destructive: true,
                                surChoix: () =>
                                  setRetrait({
                                    genre: "courses",
                                    id: cours.assignment_id,
                                    libelle: `le cours ${cours.subject.name} en ${cours.class.display_name}`,
                                  }),
                              },
                            ]}
                          />
                        )
                      : undefined
                  }
                />
              ) : charge.homerooms.length === 0 ? (
                <p className="text-small text-texte-2">
                  Aucun cours ni aucune classe ne lui est confié cette année.
                </p>
              ) : null}
              {charge.hidden_courses > 0 ? (
                <p className="text-caption text-texte-2">
                  {pluriel(charge.hidden_courses, "autre cours", "autres cours")}{" "}
                  dans des classes que votre rôle ne couvre pas.
                </p>
              ) : null}
            </div>
          )}
        </EtatLecture>
      )}
      <ConfirmDialog
        open={retrait !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setRetrait(null);
            terminer.reset();
          }
        }}
        title={`Retirer ${retrait?.libelle ?? ""} ?`}
        description={
          <p>
            {nom} perd aujourd&apos;hui l&apos;accès aux élèves concernés.
            L&apos;affectation reste dans l&apos;historique.
          </p>
        }
        confirmLabel="Retirer"
        variant="destructive"
        loading={terminer.isPending}
        loadingLabel="Retrait…"
        error={terminer.error?.message}
        onConfirm={() => {
          if (retrait) terminer.mutate(retrait);
        }}
      />
      <DialogueRemplacement
        ouvert={absence !== null}
        surFermeture={() => setAbsence(null)}
        remplace={nom}
        objets={objets}
        preselection={absence ?? []}
      />
      <ArretRemplacement
        remplacement={arret}
        surFermeture={() => setArret(null)}
      />
      <DialogueCorrection
        affectation={correction}
        surFermeture={() => setCorrection(null)}
      />
      <HistoriqueEnseignant
        enseignant={enseignant}
        nom={nom}
        ouvert={historique}
        surFermeture={() => setHistorique(false)}
      />
    </SectionPage>
  );
}
