"use client";

/**
 * Affectations par classe (US-08-03, US-08-04) : titulaire et enseignant de
 * chaque cours. Tout se fait au clavier : taper un nom, Entrée, et le focus
 * passe au cours suivant sans enseignant. Le menu de chaque poste porte le reste :
 * remplacer pour une période, heures et dates, changement à venir.
 */

import * as React from "react";
import { useSearchParams } from "next/navigation";
import {
  CalendarClock,
  History,
  TriangleAlert,
  UserRound,
  UsersRound,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { CahierMatiere } from "@/features/academic/couleurs";
import { Pagination } from "@/features/compte/pagination";
import {
  DialogueCorrection,
  DialoguePrevision,
  type AffectationCorrigee,
  type PostePrevu,
} from "@/features/personnel/dialogue-affectation";
import {
  DialogueRemplacement,
  type ObjetConfie,
} from "@/features/personnel/dialogue-remplacement";
import { heures, periode, pluriel } from "@/features/personnel/libelles";
import {
  ArretRemplacement,
  datesDuRemplacement,
} from "@/features/personnel/remplacements";
import type {
  ChangementPrevu,
  ClasseAffectations,
  Enseignant,
  LigneAffectation,
  Reference,
  Remplacement,
  VueAffectations,
} from "@/features/personnel/types";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { useAnnee, usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

/** Poste à pourvoir : le titulariat de la classe, ou un de ses cours. */
type Poste = {
  cle: string;
  genre: "homeroom" | "courses";
  libelle: string;
  /** « la classe » ou « ce cours », pour les messages. */
  objet: string;
  weekly_hours: string | null;
  enPlace: {
    id: string;
    enseignant: Reference;
    suspendu: boolean;
    depuis: string;
    jusquAu: string | null;
    /** Heures propres à cette personne ; vide : celles du cours. */
    heures: string | null;
    version: number;
  } | null;
  /** Affectation qui prendra le relais. */
  prevu: ChangementPrevu | null;
  /** En cours et à venir. */
  remplacements: Remplacement[];
  corps: { class_id: string } | { class_subject_id: string };
};

function postesDe(classe: ClasseAffectations): Poste[] {
  return [
    {
      cle: `titulaire-${classe.class.id}`,
      genre: "homeroom",
      libelle: "Titulaire de la classe",
      objet: "de la classe",
      weekly_hours: null,
      enPlace: classe.homeroom && {
        id: classe.homeroom.id,
        enseignant: classe.homeroom.teacher,
        suspendu: false,
        depuis: classe.homeroom.start_date,
        jusquAu: classe.homeroom.end_date,
        heures: null,
        version: classe.homeroom.version,
      },
      prevu: classe.homeroom_next,
      remplacements: classe.homeroom_replacements,
      corps: { class_id: classe.class.id },
    },
    ...classe.courses.map(
      (cours): Poste => ({
        cle: cours.class_subject_id,
        genre: "courses",
        libelle: cours.subject.name,
        objet: `du cours ${cours.subject.name}`,
        weekly_hours: cours.weekly_hours,
        enPlace: cours.assignment && {
          id: cours.assignment.id,
          enseignant: cours.assignment.teacher,
          suspendu: cours.assignment.status === "suspended",
          depuis: cours.assignment.start_date,
          jusquAu: cours.assignment.end_date,
          heures: cours.assignment.weekly_hours,
          version: cours.assignment.version,
        },
        prevu: cours.next,
        remplacements: cours.replacements,
        corps: { class_subject_id: cours.class_subject_id },
      }),
    ),
  ];
}

const estPourvu = (poste: Poste) => poste.enPlace?.suspendu === false;

const objetConfie = (
  poste: Poste,
  { class: { id, display_name } }: ClasseAffectations,
): ObjetConfie =>
  poste.genre === "homeroom"
    ? { id, genre: "titulariat", libelle: `Titulaire de ${display_name}` }
    : {
        id: poste.cle,
        genre: "cours",
        libelle: `${poste.libelle}, ${display_name}`,
      };

/** Ce que tient la même personne dans cette classe : souvent, on remplace tout. */
function memesMains(poste: Poste, postes: readonly Poste[]): Poste[] {
  return postes.filter(
    (autre) =>
      autre.enPlace &&
      autre.enPlace.enseignant.id === poste.enPlace?.enseignant.id,
  );
}

/** Sous le nom du poste : qui remplace, et qui prendra la suite. */
function SuitesDuPoste({ poste }: { poste: Poste }) {
  return (
    <>
      {poste.remplacements.map((remplacement) => (
        <Statut
          key={remplacement.id}
          ton="info"
          icone={UsersRound}
          // Deux dates et un nom : à 360 px, la ligne se replie au lieu de déborder.
          className="text-caption whitespace-normal"
        >
          {remplacement.substitute.display_name}{" "}
          {remplacement.state === "current" ? "remplace" : "remplacera"}{" "}
          {datesDuRemplacement(remplacement)}
        </Statut>
      ))}
      {poste.prevu ? (
        <Statut
          ton="info"
          icone={CalendarClock}
          className="text-caption whitespace-normal"
        >
          {poste.prevu.teacher.display_name} à partir du{" "}
          {formatDate(poste.prevu.start_date)}
        </Statut>
      ) : null}
    </>
  );
}

type Affectation = { poste: Poste; enseignant: Reference };
type ReponseAffectation = { warnings: { code: string; message: string }[] };

function ClasseOuverte({
  classe,
  annee,
  sansEnseignant,
  lectureSeule,
}: {
  classe: ClasseAffectations;
  annee: string;
  /** Ne montre que les postes à pourvoir. */
  sansEnseignant: boolean;
  lectureSeule: boolean;
}) {
  const champs = React.useRef(new Map<string, HTMLInputElement>());
  const aFocaliser = React.useRef<string | null>(null);
  const [annonce, setAnnonce] = React.useState("");
  const [alertes, setAlertes] = React.useState<string[]>([]);
  const [remplacement, setRemplacement] = React.useState<Affectation | null>(
    null,
  );
  const [retrait, setRetrait] = React.useState<Poste | null>(null);
  const [absence, setAbsence] = React.useState<Poste | null>(null);
  const [arret, setArret] = React.useState<Remplacement | null>(null);
  const [correction, setCorrection] =
    React.useState<AffectationCorrigee | null>(null);
  const [prevision, setPrevision] = React.useState<PostePrevu | null>(null);
  const [annulation, setAnnulation] = React.useState<Poste | null>(null);
  const postes = postesDe(classe);
  const visibles = sansEnseignant
    ? postes.filter((poste) => !estPourvu(poste))
    : postes;
  const modifiable = classe.editable && !lectureSeule;
  const relire = ["/staff", "/academics/classes", "/timetable"];

  const affecter = useEcriture<Affectation, ReponseAffectation>({
    chemin: ({ poste }) => `/staff/assignments/${poste.genre}`,
    corps: ({ poste, enseignant }) => ({
      ...poste.corps,
      teacher_id: enseignant.id,
      // Refusé si quelqu'un d'autre a changé ce poste entre-temps.
      replaces_id:
        poste.enPlace && !poste.enPlace.suspendu ? poste.enPlace.id : null,
    }),
    invalide: relire,
    apresSucces: ({ warnings }, { poste, enseignant }) => {
      setRemplacement(null);
      setAlertes(warnings.map(({ message }) => message));
      setAnnonce(`${poste.libelle} : ${enseignant.display_name}.`);
      const rang = postes.findIndex(({ cle }) => cle === poste.cle);
      const suivant = [...postes.slice(rang + 1), ...postes.slice(0, rang)].find(
        (candidat) => !estPourvu(candidat),
      );
      aFocaliser.current = suivant?.cle ?? poste.cle;
    },
  });
  const { isPending: enCoursDEnvoi, submittedAt } = affecter;
  React.useEffect(() => {
    // Le champ envoyé est inactif jusqu'à la réponse : il ne peut reprendre
    // le focus qu'ensuite. `submittedAt` couvre une réponse si rapide que
    // l'envoi en cours n'est jamais affiché.
    if (enCoursDEnvoi || !aFocaliser.current) return;
    champs.current.get(aFocaliser.current)?.focus();
    aFocaliser.current = null;
  }, [enCoursDEnvoi, submittedAt]);
  const terminer = useEcriture<Poste>({
    chemin: (poste) =>
      `/staff/assignments/${poste.genre}/${poste.enPlace?.id}/end`,
    corps: () => ({}),
    invalide: relire,
    apresSucces: (_, poste) => {
      setRetrait(null);
      setAlertes([]);
      setAnnonce(`${poste.libelle} : plus d'enseignant.`);
    },
  });

  const annuler = useEcriture<Poste>({
    chemin: (poste) =>
      `/staff/assignments/${poste.genre}/${poste.prevu?.id}/end`,
    corps: () => ({}),
    invalide: relire,
    succes: "Changement annulé.",
    apresSucces: () => setAnnulation(null),
  });

  const actionsDe = (poste: Poste) => {
    const { enPlace, prevu } = poste;
    const nomDuPoste =
      poste.genre === "homeroom"
        ? `Titulaire de ${classe.class.display_name}`
        : `${poste.libelle} en ${classe.class.display_name}`;
    return [
      enPlace && {
        libelle: "Remplacer pour une période",
        surChoix: () => setAbsence(poste),
      },
      enPlace &&
        !enPlace.suspendu && {
          libelle: poste.genre === "courses" ? "Heures et dates" : "Date de fin",
          surChoix: () =>
            setCorrection({
              id: enPlace.id,
              genre: poste.genre,
              libelle: nomDuPoste,
              enseignant: enPlace.enseignant.display_name,
              duCours: enPlace.heures ? null : poste.weekly_hours,
              heures: enPlace.heures,
              debut: enPlace.depuis,
              fin: enPlace.jusquAu,
              version: enPlace.version,
            }),
        },
      !prevu && {
        libelle: enPlace ? "Prévoir un changement" : "Affecter à des dates",
        surChoix: () =>
          setPrevision({
            genre: poste.genre,
            libelle: nomDuPoste,
            corps: poste.corps,
            duCours: poste.weekly_hours,
            enPlace:
              enPlace && !enPlace.suspendu
                ? {
                    id: enPlace.id,
                    enseignant: enPlace.enseignant.display_name,
                  }
                : null,
          }),
      },
      ...poste.remplacements.map((remplacement) => ({
        libelle:
          remplacement.state === "current"
            ? `Arrêter le remplacement par ${remplacement.substitute.display_name}`
            : `Annuler le remplacement ${datesDuRemplacement(remplacement)}`,
        destructive: true,
        surChoix: () => setArret(remplacement),
      })),
      prevu && {
        libelle: "Annuler le changement prévu",
        destructive: true,
        surChoix: () => setAnnulation(poste),
      },
    ];
  };

  function choisir(poste: Poste, enseignant: Enseignant | Reference | null) {
    affecter.reset();
    terminer.reset();
    if (!enseignant) {
      // « Effacer le choix » disparaît avec l'enseignant : c'est au champ que
      // le dialogue doit rendre le focus.
      champs.current.get(poste.cle)?.focus();
      if (poste.enPlace) setRetrait(poste);
      return;
    }
    if (enseignant.id === poste.enPlace?.enseignant.id) return;
    const choix = {
      poste,
      enseignant: { id: enseignant.id, display_name: enseignant.display_name },
    };
    // Pourvoir un poste vacant est sans perte ; remplacer coupe un accès.
    if (estPourvu(poste)) setRemplacement(choix);
    else affecter.mutate(choix);
  }

  const erreur =
    affecter.error && !remplacement ? affecter.error : undefined;

  return (
    <div className="flex min-w-0 flex-col gap-4">
      {erreur ? (
        <Alerte ton="danger" titre={erreur.message} />
      ) : null}
      {alertes.length > 0 ? (
        <Alerte ton="attention" titre="Affectation enregistrée, à vérifier">
          {alertes.map((message) => (
            <p key={message}>{message}</p>
          ))}
        </Alerte>
      ) : null}
      {/* Filtré, le poste pourvu quitte la liste : la phrase dit ce qui a été fait. */}
      <p
        role="status"
        className={sansEnseignant ? "text-small font-medium empty:hidden" : "sr-only"}
      >
        {annonce}
      </p>
      {!modifiable ? (
        <p className="text-small text-texte-2">
          {lectureSeule
            ? "Cette année est clôturée : ses affectations se consultent sans se modifier."
            : "Votre rôle permet de consulter cette classe, pas de la modifier."}
        </p>
      ) : null}
      <ul
        aria-label={`Postes de ${classe.class.display_name}`}
        className="flex flex-col empty:hidden"
      >
        {visibles.map((poste) => {
          const pourvu = estPourvu(poste);
          const enCours =
            affecter.isPending && affecter.variables?.poste.cle === poste.cle;
          return (
            <li
              key={poste.cle}
              className={cn(
                "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-2.5 border-b border-separateur py-3 last:border-b-0 md:grid-cols-[minmax(0,1fr)_4rem_minmax(0,22rem)] md:py-2.5",
                poste.genre === "homeroom" && "pb-4",
              )}
            >
              <div className="flex min-w-0 items-center gap-3">
                {poste.genre === "homeroom" ? (
                  <span
                    aria-hidden="true"
                    className="inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-toile text-encre-toile"
                  >
                    <UserRound strokeWidth={1.9} className="size-4.5" />
                  </span>
                ) : (
                  <CahierMatiere nom={poste.libelle} />
                )}
                <div className="flex min-w-0 flex-col gap-0.5">
                  <span className="text-small font-semibold">{poste.libelle}</span>
                  {pourvu && poste.enPlace ? (
                    <span className="text-caption text-texte-2">
                      {periode(poste.enPlace.depuis, poste.enPlace.jusquAu)}
                    </span>
                  ) : (
                    <Statut
                      ton="warning"
                      icone={TriangleAlert}
                      className="text-caption whitespace-normal"
                    >
                      {poste.enPlace
                        ? `${poste.enPlace.enseignant.display_name} est suspendu`
                        : poste.genre === "homeroom"
                          ? "Sans titulaire"
                          : "Sans enseignant"}
                    </Statut>
                  )}
                  <SuitesDuPoste poste={poste} />
                </div>
              </div>
              <span className="text-right text-small text-texte-2 tabular">
                {poste.genre === "courses" ? heures(poste.weekly_hours) : ""}
              </span>
              {modifiable ? (
                <div className="col-span-2 flex min-w-0 items-center gap-1 md:col-span-1">
                  <SelecteurRecherche<Enseignant | Reference>
                    ref={(champ) => {
                      if (champ) champs.current.set(poste.cle, champ);
                      else champs.current.delete(poste.cle);
                    }}
                    className="min-w-0 flex-1"
                    aria-label={
                      poste.genre === "homeroom"
                        ? `Titulaire de ${classe.class.display_name}`
                        : `Enseignant du cours ${poste.libelle}`
                    }
                    chemin="/staff/teachers"
                    parametres={{ assignable: true, year_id: annee }}
                    cleDe={(enseignant) => enseignant.id}
                    libelleDe={(enseignant) => enseignant.display_name}
                    detailDe={(enseignant) =>
                      "assigned_hours" in enseignant
                        ? `${heures(enseignant.assigned_hours)} confiées${
                            enseignant.contract_hours
                              ? ` sur ${heures(enseignant.contract_hours)}`
                              : ""
                          }`
                        : null
                    }
                    valeur={
                      enCours
                        ? (affecter.variables?.enseignant ?? null)
                        : pourvu && poste.enPlace
                          ? poste.enPlace.enseignant
                          : null
                    }
                    surChangement={(enseignant) => choisir(poste, enseignant)}
                    invite="Choisir un enseignant"
                    aucun="Aucun enseignant disponible ne correspond."
                    disabled={enCours}
                  />
                  <MenuActions
                    libelle={
                      poste.genre === "homeroom"
                        ? `Actions pour le titulaire de ${classe.class.display_name}`
                        : `Actions pour ${poste.libelle}`
                    }
                    actions={actionsDe(poste)}
                  />
                </div>
              ) : (
                <span className="col-span-2 text-small md:col-span-1">
                  {pourvu ? (
                    poste.enPlace?.enseignant.display_name
                  ) : (
                    <span className="text-texte-3">—</span>
                  )}
                </span>
              )}
            </li>
          );
        })}
      </ul>
      {classe.courses.length === 0 ? (
        <p className="text-small text-texte-2">
          Cette classe n&apos;a pas encore de cours. Ils se définissent dans la
          fiche de la classe.
        </p>
      ) : visibles.length === 0 ? (
        <p className="text-small text-texte-2">
          Tous les cours de cette classe ont un enseignant.
        </p>
      ) : null}

      <ConfirmDialog
        open={remplacement !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setRemplacement(null);
            affecter.reset();
          }
        }}
        title={`Remplacer ${remplacement?.poste.enPlace?.enseignant.display_name ?? ""} ?`}
        description={
          <>
            <p>
              {remplacement?.enseignant.display_name} devient responsable{" "}
              {remplacement?.poste.objet} en {classe.class.display_name} dès
              aujourd&apos;hui.{" "}
              {remplacement?.poste.enPlace?.enseignant.display_name} en perd
              l&apos;accès, et reste dans l&apos;historique.
            </p>
            <p>
              Pour une absence, choisissez plutôt « Remplacer pour une période »
              dans le menu de la ligne : tout lui reviendra ensuite.
            </p>
          </>
        }
        confirmLabel="Remplacer"
        loading={affecter.isPending}
        error={affecter.error?.message}
        onConfirm={() => {
          if (remplacement) affecter.mutate(remplacement);
        }}
      />
      <ConfirmDialog
        open={retrait !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setRetrait(null);
            terminer.reset();
          }
        }}
        title={`Retirer ${retrait?.enPlace?.enseignant.display_name ?? ""} ?`}
        description={
          <p>
            Plus personne ne sera responsable {retrait?.objet} en{" "}
            {classe.class.display_name}. L&apos;affectation reste dans
            l&apos;historique.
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
        remplace={absence?.enPlace?.enseignant.display_name ?? ""}
        objets={
          absence
            ? memesMains(absence, postes).map((poste) =>
                objetConfie(poste, classe),
              )
            : []
        }
        preselection={absence ? [objetConfie(absence, classe).id] : []}
      />
      <ArretRemplacement
        remplacement={arret}
        surFermeture={() => setArret(null)}
      />
      <DialogueCorrection
        affectation={correction}
        surFermeture={() => setCorrection(null)}
      />
      <DialoguePrevision
        poste={prevision}
        surFermeture={() => setPrevision(null)}
      />
      <ConfirmDialog
        open={annulation !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setAnnulation(null);
            annuler.reset();
          }
        }}
        title="Annuler le changement prévu ?"
        description={
          <p>
            {annulation?.prevu?.teacher.display_name} ne sera pas responsable{" "}
            {annulation?.objet} en {classe.class.display_name} à partir du{" "}
            {annulation?.prevu ? formatDate(annulation.prevu.start_date) : ""}.
            {annulation?.enPlace
              ? ` ${annulation.enPlace.enseignant.display_name} continue.`
              : ""}
          </p>
        }
        confirmLabel="Annuler le changement"
        cancelLabel="Le garder"
        variant="destructive"
        loading={annuler.isPending}
        error={annuler.error?.message}
        onConfirm={() => {
          if (annulation) annuler.mutate(annulation);
        }}
      />
    </div>
  );
}

const STATUTS_HISTORIQUE = {
  planned: "À venir",
  active: "En cours",
  suspended: "Suspendue",
  replaced: "Remplacée",
  ended: "Terminée",
  cancelled: "Annulée",
} as const;

const ETATS_REMPLACEMENT: Record<Remplacement["state"], string> = {
  upcoming: "À venir",
  current: "En cours",
  past: "Terminé",
  cancelled: "Annulé",
};

const HISTORIQUE_PAR_PAGE = 50;

/** Une ligne de l'historique : qui, quoi et quand, où cela en est. */
type EntreeHistorique = { nom: string; detail: string; etat: string };

const deLAffectation = (affectation: LigneAffectation): EntreeHistorique => ({
  nom: affectation.teacher.display_name,
  detail: `${affectation.subject?.name ?? "Titulaire"} · ${periode(affectation.start_date, affectation.end_date)}`,
  etat: STATUTS_HISTORIQUE[affectation.status],
});

const duRemplacement = (remplacement: Remplacement): EntreeHistorique => ({
  nom: remplacement.substitute.display_name,
  detail: [
    remplacement.subject?.name ?? "Titulaire",
    `à la place de ${remplacement.replaced.display_name}, ${datesDuRemplacement(remplacement)}`,
    remplacement.reason,
  ]
    .filter(Boolean)
    .join(" · "),
  etat: ETATS_REMPLACEMENT[remplacement.state],
});

function ListeHistorique<T extends { id: string }>({
  chemin,
  parametres,
  libelle,
  aucun,
  entree,
}: {
  chemin: string;
  parametres: Record<string, string>;
  libelle: string;
  aucun: string;
  entree: (ligne: T) => EntreeHistorique;
}) {
  const [page, setPage] = React.useState(1);
  const lecture = useLecture<PageApi<T>>(chemin, {
    parametres: { ...parametres, page, page_size: HISTORIQUE_PAR_PAGE },
    garderPrecedent: true,
  });
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="L'historique n'a pas pu être chargé."
      chargement={<SkeletonTable rows={3} columns={2} />}
      estVide={({ total }) => total === 0}
      vide={<p className="text-small text-texte-2">{aucun}</p>}
    >
      {({ items, total }) => (
        <div className="flex flex-col gap-2">
          <ul aria-label={libelle} className="flex flex-col">
            {items.map((ligne) => {
              const { nom, detail, etat } = entree(ligne);
              return (
                <li
                  key={ligne.id}
                  className="flex items-start justify-between gap-4 border-b border-separateur py-2.5 text-small last:border-b-0"
                >
                  <span className="flex flex-col">
                    <span className="font-medium">{nom}</span>
                    <span className="text-texte-2">{detail}</span>
                  </span>
                  <span className="text-texte-2">{etat}</span>
                </li>
              );
            })}
          </ul>
          <Pagination
            libelle={`Pagination : ${libelle.toLowerCase()}`}
            page={page}
            pages={Math.ceil(total / HISTORIQUE_PAR_PAGE)}
            surPage={setPage}
          />
        </div>
      )}
    </EtatLecture>
  );
}

function Historique({ classe, annee }: { classe: string; annee: string }) {
  const deLaClasse = { class_id: classe, year_id: annee };
  return (
    <div className="flex flex-col gap-6">
      <ListeHistorique
        chemin="/staff/assignments/homeroom"
        parametres={{ ...deLaClasse, status: "all" }}
        libelle="Titulaires"
        aucun="Aucun titulaire n'a encore été désigné."
        entree={deLAffectation}
      />
      <ListeHistorique
        chemin="/staff/assignments/courses"
        parametres={{ ...deLaClasse, status: "all" }}
        libelle="Cours"
        aucun="Aucun cours n'a encore été confié."
        entree={deLAffectation}
      />
      <ListeHistorique
        chemin="/staff/replacements"
        parametres={{ ...deLaClasse, state: "all" }}
        libelle="Remplacements"
        aucun="Personne n'a encore été remplacé."
        entree={duRemplacement}
      />
    </div>
  );
}

/** Valeur du filtre dans l'adresse. */
const SANS_ENSEIGNANT = "sans-enseignant";

function aPourvoir(classe: ClasseAffectations): string {
  const manques = [
    classe.homeroom ? null : "sans titulaire",
    classe.unassigned_count > 0
      ? `${classe.unassigned_count} cours à pourvoir`
      : null,
  ].filter(Boolean);
  return manques.join(", ");
}

function Vue({
  vue,
  lectureSeule,
}: {
  vue: VueAffectations;
  lectureSeule: boolean;
}) {
  const recherche = useSearchParams();
  const [historique, setHistorique] = React.useState(false);
  const demandee = recherche.get("classe");
  const sansEnseignant = recherche.get("filtre") === SANS_ENSEIGNANT;
  const incompletes = vue.items.filter((classe) => aPourvoir(classe) !== "");
  // Son dernier poste pourvu, la classe reste ouverte : une alerte est peut-être à lire.
  const [premiere, setPremiere] = React.useState(() => incompletes[0]?.class.id);
  const proposees = sansEnseignant
    ? vue.items.filter(
        (classe) =>
          aPourvoir(classe) !== "" ||
          classe.class.id === (demandee ?? premiere),
      )
    : vue.items;
  const ouverte =
    proposees.find(({ class: { id } }) => id === demandee) ??
    proposees.find(({ class: { id } }) => id === premiere) ??
    proposees[0];
  function filtrer(valeur: string) {
    // La classe ouverte n'a peut-être plus rien à pourvoir.
    setPremiere(incompletes[0]?.class.id);
    remplacerParametres({
      filtre: valeur === SANS_ENSEIGNANT ? SANS_ENSEIGNANT : null,
      classe: null,
    });
  }
  const filtre = (
    <ChoixSegmente
      libelle="Classes à montrer"
      segments={[
        { valeur: "toutes", libelle: "Toutes" },
        {
          valeur: SANS_ENSEIGNANT,
          libelle: `Sans enseignant (${incompletes.length})`,
        },
      ]}
      valeur={sansEnseignant ? SANS_ENSEIGNANT : "toutes"}
      surChangement={filtrer}
      className="self-start"
    />
  );
  if (!ouverte) {
    return (
      <div className="flex flex-col gap-6">
        {filtre}
        <EmptyState
          title="Toutes les classes ont leurs enseignants."
          action={
            <Button variant="secondary" onClick={() => filtrer("toutes")}>
              Voir toutes les classes
            </Button>
          }
        />
      </div>
    );
  }

  const ouvrir = (id: string) => remplacerParametres({ classe: id });

  return (
    <div className="grid grid-cols-1 gap-6 lg:grid-cols-[260px_minmax(0,1fr)] lg:gap-x-8">
      <div className="flex lg:col-span-2">{filtre}</div>
      <div className="min-w-0 lg:hidden">
        <Select value={ouverte.class.id} onValueChange={ouvrir}>
          <SelectTrigger aria-label="Classe">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {proposees.map((classe) => (
              <SelectItem key={classe.class.id} value={classe.class.id}>
                {classe.class.display_name}
                {aPourvoir(classe) ? ` (${aPourvoir(classe)})` : ""}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      <nav
        aria-label="Classes"
        className="hidden lg:block"
      >
        <ul className="-ml-4 flex flex-col gap-1">
          {proposees.map((classe) => {
            const manque = aPourvoir(classe);
            const active = classe.class.id === ouverte.class.id;
            return (
              <li key={classe.class.id}>
                <button
                  type="button"
                  aria-current={active ? "true" : undefined}
                  onClick={() => ouvrir(classe.class.id)}
                  className={cn(
                    "flex w-full flex-col items-start gap-0.5 rounded-lg px-4 py-2.5 text-left text-small font-semibold transition-colors hover:bg-survol",
                    active && "bg-selection hover:bg-selection",
                  )}
                >
                  {classe.class.display_name}
                  {manque ? (
                    <Statut
                      ton="warning"
                      icone={TriangleAlert}
                      className="text-caption font-normal"
                    >
                      {manque.charAt(0).toUpperCase() + manque.slice(1)}
                    </Statut>
                  ) : (
                    <span className="text-caption font-normal text-texte-2">
                      Complète
                    </span>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      </nav>
      <section
        aria-labelledby="classe-ouverte"
        className="flex min-w-0 flex-col gap-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 id="classe-ouverte" className="text-title font-semibold">
            {ouverte.class.display_name}
          </h2>
          <Button variant="ghost" onClick={() => setHistorique(true)}>
            <History aria-hidden="true" className="size-4.5" />
            Historique
          </Button>
        </div>
        <ClasseOuverte
          key={ouverte.class.id}
          classe={ouverte}
          annee={vue.year.id}
          sansEnseignant={sansEnseignant}
          lectureSeule={lectureSeule}
        />
      </section>
      <Sheet open={historique} onOpenChange={setHistorique}>
        <SheetContent
          titre="Historique des affectations"
          description={`${ouverte.class.display_name}, année ${vue.year.name}`}
        >
          <Historique classe={ouverte.class.id} annee={vue.year.id} />
        </SheetContent>
      </Sheet>
    </div>
  );
}

export function EcranAffectations() {
  const { peut } = usePermissions();
  const { annee, lectureSeule } = useAnnee();
  const lecture = useLecture<VueAffectations>(
    annee ? "/staff/assignments/overview" : null,
    { parametres: { year_id: annee?.id } },
  );
  const bilan = lecture.data?.summary;

  return (
    <CorpsPage>
      <EntetePage
        titre="Affectations"
        contexte={
          bilan
            ? [
                annee?.name,
                bilan.unassigned_courses > 0
                  ? `${bilan.unassigned_courses} cours sans enseignant`
                  : "Tous les cours ont un enseignant",
                bilan.classes_without_homeroom > 0
                  ? `${pluriel(bilan.classes_without_homeroom, "classe")} sans titulaire`
                  : null,
              ]
            : annee?.name
        }
      />
      {!annee ? (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Les affectations portent sur une année : ouvrez-en une dans la configuration."
        />
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="Les affectations n'ont pas pu être chargées."
          chargement={<SkeletonTable rows={8} columns={3} />}
          estVide={({ items }) => items.length === 0}
          vide={
            <EmptyState
              title="Aucune classe à afficher cette année."
              description={
                peut("academic.class.manage")
                  ? "Créez d'abord les classes et leurs cours dans Scolarité."
                  : "Votre rôle ne couvre aucune classe de cette année."
              }
            />
          }
        >
          {(vue) => (
            <Vue key={vue.year.id} vue={vue} lectureSeule={lectureSeule} />
          )}
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
