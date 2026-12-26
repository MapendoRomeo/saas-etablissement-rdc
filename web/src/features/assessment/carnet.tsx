"use client";

/**
 * Carnet d'un cours (UX-ASM-04) : les élèves en lignes, les évaluations d'une période
 * en colonnes, la moyenne au bout. Chaque note s'enregistre comme sur la page de son
 * évaluation : mêmes bornes, même version, même période fermée.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { EyeOff, Lock, MessageSquare, NotebookPen, Plus } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { FormulaireEvaluation } from "@/features/assessment/formulaire-evaluation";
import {
  Conflit,
  interpreterFrappe,
} from "@/features/assessment/grille-saisie";
import { PastilleMatiere } from "@/features/assessment/matiere";
import { compter, enChamp, pourcentage } from "@/features/assessment/outils";
import {
  useSaisies,
  type FeuilleSaisie,
  type LigneSaisie,
  type Saisies,
} from "@/features/assessment/saisie-notes";
import type {
  Carnet,
  ColonneCarnet,
  Cours,
  LigneCarnet,
  NoteCarnet,
} from "@/features/assessment/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, formatDecimal, formatTime } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { useAnnee } from "@/lib/session";
import { cn } from "@/lib/utils";

const noteDe = (eleve: LigneCarnet, evaluation: string) =>
  eleve.marks.find((note) => note.evaluation_id === evaluation);

/** Une évaluation du carnet, sous la forme attendue par la saisie. */
function feuilleDe(carnet: Carnet, evaluation: ColonneCarnet): FeuilleSaisie {
  return {
    evaluation,
    editable: evaluation.editable,
    marks: carnet.students.map((eleve) => {
      const note = noteDe(eleve, evaluation.id);
      return {
        enrollment_id: eleve.enrollment_id,
        score: note?.score ?? null,
        is_absent: note?.is_absent ?? false,
        comment: note?.comment ?? null,
        version: note?.version ?? null,
      };
    }),
  };
}

/** Va d'un élève à l'autre dans la même évaluation. */
function voisine(depuis: HTMLInputElement, pas: number): void {
  const colonne = Array.from(
    depuis
      .closest("table")
      ?.querySelectorAll<HTMLInputElement>("input[data-colonne]") ?? [],
  ).filter((cellule) => cellule.dataset.colonne === depuis.dataset.colonne);
  const cible = colonne[colonne.indexOf(depuis) + pas];
  if (!cible) return;
  cible.focus();
  cible.select();
}

const EN_TETE =
  "border-b border-separateur bg-fond px-2 py-2 align-bottom text-caption font-medium text-texte-2";
const CELLULE = "border-b border-separateur px-2 py-1.5";
/** Le nom reste à l'écran quand les évaluations défilent. */
const FIGEE = "sticky left-0 z-10 bg-fond pl-0";

function TitreEvaluation({ evaluation }: { evaluation: ColonneCarnet }) {
  const publiee = evaluation.status === "published";
  return (
    <span className="flex flex-col items-end gap-0.5 text-right">
      <Link
        href={`/enseignement/evaluations/${evaluation.id}`}
        className="line-clamp-2 rounded-sm font-semibold text-texte-1 underline-offset-3 hover:underline"
      >
        {evaluation.title}
      </Link>
      <span className="tabular">
        sur {formatDecimal(evaluation.max_score)},{" "}
        {formatDate(evaluation.evaluation_date)}
      </span>
      <span className="inline-flex items-center gap-1">
        {publiee && !evaluation.visible_to_families ? (
          <>
            <EyeOff aria-hidden="true" className="size-3.5" />
            Masquée
          </>
        ) : publiee ? (
          "Publiée"
        ) : evaluation.editable ? (
          "En saisie"
        ) : (
          <>
            <Lock aria-hidden="true" className="size-3.5" />
            Fermée
          </>
        )}
      </span>
    </span>
  );
}

/** Note déjà publiée, ou d'une période fermée : elle se lit seulement. */
function NoteLue({
  note,
  attendue,
}: {
  note: NoteCarnet | undefined;
  attendue: boolean;
}) {
  if (note?.is_absent) return <span className="text-texte-2">Abs</span>;
  if (note?.score) return enChamp(note.score);
  return (
    <span className="text-texte-3">
      —{attendue ? <span className="sr-only"> note manquante</span> : null}
    </span>
  );
}

function CelluleSaisie({
  ligne,
  libelle,
  evaluation,
  commentee,
  idErreur,
  saisies,
  surCollage,
}: {
  ligne: LigneSaisie;
  libelle: string;
  evaluation: ColonneCarnet;
  commentee: boolean;
  idErreur: string;
  saisies: Saisies;
  surCollage: (evenement: React.ClipboardEvent<HTMLInputElement>) => void;
}) {
  const invalide = ligne.etat === "invalide";
  const aRegler = invalide || ligne.etat === "conflit";
  return (
    <span className="relative inline-flex">
      <input
        data-colonne={evaluation.id}
        type="text"
        inputMode="decimal"
        autoComplete="off"
        aria-label={libelle}
        aria-invalid={invalide || undefined}
        aria-describedby={aRegler ? idErreur : undefined}
        value={ligne.texte}
        readOnly={ligne.etat === "conflit"}
        onChange={(evenement) =>
          saisies.saisir(
            ligne.id,
            interpreterFrappe(ligne.texte, evenement.target.value),
          )
        }
        onBlur={() => saisies.mettreEnForme(ligne.id)}
        onFocus={(evenement) => evenement.target.select()}
        onPaste={surCollage}
        onKeyDown={(evenement) => {
          const { key, shiftKey, currentTarget } = evenement;
          if (key === "Escape") return saisies.annuler(ligne.id);
          const pas =
            key === "ArrowDown" || (key === "Enter" && !shiftKey)
              ? 1
              : key === "ArrowUp" || (key === "Enter" && shiftKey)
                ? -1
                : 0;
          if (pas === 0) return;
          evenement.preventDefault();
          voisine(currentTarget, pas);
        }}
        className={cn(
          "h-11 w-18 rounded-md border border-bordure-champ bg-fond px-2 text-right font-semibold tabular focus-visible:border-action focus-visible:outline-2 focus-visible:-outline-offset-1",
          ligne.texte === "" && "border-dashed",
          "aria-invalid:border-danger aria-invalid:bg-danger-fond aria-invalid:text-danger",
          ligne.etat === "conflit" && "border-alerte",
        )}
      />
      {commentee ? (
        <MessageSquare
          aria-label="Commentée"
          className="absolute -top-1 -right-1 size-3.5 rounded-sm bg-fond text-texte-3"
        />
      ) : null}
    </span>
  );
}

/** Ce qui attend un choix ou une correction, nommé : une cellule est trop petite. */
function ARegler({
  carnet,
  saisies,
  prefixe,
}: {
  carnet: Carnet;
  saisies: Saisies;
  prefixe: string;
}) {
  const lignes = carnet.students.flatMap((eleve) =>
    carnet.evaluations.flatMap((evaluation) => {
      const ligne = saisies.ligne(evaluation.id, eleve.enrollment_id);
      return ligne?.etat === "invalide" || ligne?.etat === "conflit"
        ? [{ ligne, nom: eleve.student.display_name, titre: evaluation.title }]
        : [];
    }),
  );
  if (lignes.length === 0) return null;
  return (
    <Alerte
      ton="attention"
      titre={`${compter(lignes.length, "note")} à régler avant d'être enregistrée${lignes.length > 1 ? "s" : ""}.`}
    >
      <ul className="flex flex-col gap-2">
        {lignes.map(({ ligne, nom, titre }) => (
          <li key={ligne.id} id={`${prefixe}${ligne.id}`}>
            <strong>{nom}</strong>, {titre}
            {ligne.erreur ? ` : ${ligne.erreur}` : null}
            {ligne.etat === "conflit" ? (
              <Conflit ligne={ligne} nom={nom} saisie={saisies} />
            ) : null}
          </li>
        ))}
      </ul>
    </Alerte>
  );
}

function GrilleCarnet({ carnet }: { carnet: Carnet }) {
  const prefixe = React.useId();
  const saisies = useSaisies(
    carnet.evaluations.map((evaluation) => feuilleDe(carnet, evaluation)),
  );
  useAvertissementSortie(saisies.nonEnregistre);
  const modifiables = carnet.evaluations.filter(({ editable }) => editable);

  function coller(
    evenement: React.ClipboardEvent<HTMLInputElement>,
    rang: number,
    evaluation: ColonneCarnet,
  ) {
    const lignes = evenement.clipboardData
      .getData("text")
      .replace(/\r?\n$/, "")
      .split(/\r?\n/)
      .map((ligne) => ligne.split("\t"));
    if (lignes.length < 2 && (lignes[0]?.length ?? 0) < 2) return;
    evenement.preventDefault();
    const debut = modifiables.indexOf(evaluation);
    lignes.forEach((valeurs, y) =>
      valeurs.forEach((valeur, x) => {
        const colonne = modifiables[debut + x];
        const eleve = carnet.students[rang + y];
        const ligne =
          colonne && eleve
            ? saisies.ligne(colonne.id, eleve.enrollment_id)
            : undefined;
        if (ligne) saisies.saisir(ligne.id, interpreterFrappe("", valeur.trim()));
      }),
    );
  }

  const manquantes = carnet.students.reduce(
    (total, eleve) => total + eleve.missing_marks,
    0,
  );
  const etat = saisies.enEnvoi
    ? "Enregistrement…"
    : saisies.enAttente
      ? "Modifications non enregistrées"
      : saisies.enregistreA
        ? `Enregistré à ${formatTime(saisies.enregistreA)}`
        : null;
  return (
    <>
      {saisies.erreur ? (
        saisies.erreur.definitive ? (
          <AlerteErreur
            titre={saisies.erreur.message}
            requestId={saisies.erreur.requestId}
          />
        ) : (
          <Alerte
            ton="attention"
            titre="Des notes ne sont pas encore enregistrées."
          >
            {saisies.erreur.message}
          </Alerte>
        )
      ) : null}
      <ARegler carnet={carnet} saisies={saisies} prefixe={prefixe} />
      <div className="overflow-x-auto">
        <table className="w-full border-separate border-spacing-0 text-small">
          <caption className="sr-only">
            Carnet de {carnet.subject.name}, {carnet.class.display_name},{" "}
            {carnet.period.name}. Entrée ou flèche bas passe à l&apos;élève
            suivant, Tab à l&apos;évaluation suivante. Tapez A pour un absent.
          </caption>
          <thead>
            <tr>
              <th
                scope="col"
                className={cn(EN_TETE, FIGEE, "min-w-40 text-left")}
              >
                Élève
              </th>
              {carnet.evaluations.map((evaluation) => (
                <th
                  key={evaluation.id}
                  scope="col"
                  className={cn(EN_TETE, "max-w-36 min-w-26")}
                >
                  <TitreEvaluation evaluation={evaluation} />
                </th>
              ))}
              <th scope="col" className={cn(EN_TETE, "min-w-24 text-right")}>
                Moyenne
              </th>
            </tr>
          </thead>
          <tbody>
            {carnet.students.map((eleve, rang) => (
              <tr key={eleve.enrollment_id}>
                <th
                  scope="row"
                  className={cn(CELLULE, FIGEE, "text-left font-normal")}
                >
                  <span className="block font-medium break-words text-texte-1">
                    {eleve.student.display_name}
                  </span>
                  <span className="block text-caption text-texte-2 tabular">
                    {eleve.student.matricule}
                  </span>
                </th>
                {carnet.evaluations.map((evaluation) => {
                  const note = noteDe(eleve, evaluation.id);
                  const ligne = saisies.ligne(
                    evaluation.id,
                    eleve.enrollment_id,
                  );
                  return (
                    <td
                      key={evaluation.id}
                      className={cn(CELLULE, "text-right tabular")}
                    >
                      {evaluation.editable && ligne ? (
                        <CelluleSaisie
                          ligne={ligne}
                          libelle={`${eleve.student.display_name}, ${evaluation.title}, sur ${formatDecimal(evaluation.max_score)}`}
                          evaluation={evaluation}
                          commentee={ligne.commentaire !== ""}
                          idErreur={`${prefixe}${ligne.id}`}
                          saisies={saisies}
                          surCollage={(evenement) =>
                            coller(evenement, rang, evaluation)
                          }
                        />
                      ) : (
                        <NoteLue
                          note={note}
                          attendue={
                            evaluation.category.kind !== "remedial" &&
                            eleve.joined_on <= evaluation.evaluation_date
                          }
                        />
                      )}
                    </td>
                  );
                })}
                <td
                  className={cn(
                    CELLULE,
                    "text-right font-semibold whitespace-nowrap tabular",
                  )}
                >
                  {pourcentage(eleve.percentage)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="text-caption text-texte-2">
        Moyenne calculée comme au bulletin : chaque catégorie est ramenée à son
        maximum.{" "}
        {carnet.provisional
          ? "Elle est provisoire : elle compte aussi des notes qui ne sont pas encore publiées."
          : null}
      </p>
      {modifiables.length > 0 ? (
        <BarreActions
          resume={[
            manquantes > 0
              ? compter(manquantes, "note manquante", "notes manquantes")
              : "Aucune note ne manque",
            etat,
          ]
            .filter(Boolean)
            .join(" · ")}
        >
          <Button
            variant="secondary"
            disabled={!saisies.enAttente || saisies.enEnvoi}
            onClick={() => void saisies.enregistrer()}
          >
            Enregistrer maintenant
          </Button>
        </BarreActions>
      ) : null}
    </>
  );
}

function ContenuCarnet({ carnet }: { carnet: Carnet }) {
  const [creation, setCreation] = React.useState(false);
  const parents = new Set(carnet.periods.map((p) => p.parent_period_id));
  const { evaluations, period } = carnet;
  const creer = carnet.can_create ? (
    <Button onClick={() => setCreation(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Créer une évaluation
    </Button>
  ) : null;
  return (
    <CorpsPage>
      <EntetePage
        titre="Carnet du cours"
        precision={carnet.class.display_name}
        avant={
          <PastilleMatiere
            nom={carnet.subject.name}
            taille="lg"
            className="max-md:hidden"
          />
        }
        contexte={[
          carnet.subject.name,
          carnet.teacher?.display_name ?? "Sans enseignant",
          `coefficient ${formatDecimal(carnet.coefficient)}`,
        ]}
        actions={creer}
      />
      <div className="flex flex-wrap items-center gap-2">
        <Select
          value={period.id}
          onValueChange={(period_id) => remplacerParametres({ period_id })}
        >
          <SelectTrigger aria-label="Période" className="w-fit min-w-44">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {carnet.periods.map((p) => (
              <SelectItem key={p.id} value={p.id}>
                {parents.has(p.id) ? `${p.name} (en entier)` : p.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button asChild variant="ghost">
          <Link href="/enseignement/carnet">Changer de cours</Link>
        </Button>
      </div>
      {!period.open ? (
        <Alerte titre={`« ${period.name} » est fermée à la saisie.`}>
          Les notes se consultent seulement.
        </Alerte>
      ) : null}
      {carnet.students.length === 0 ? (
        <EmptyState
          title="Aucun élève n'est inscrit dans cette classe."
          description="Les notes se saisissent dès qu'un élève y est inscrit."
        />
      ) : evaluations.length === 0 ? (
        <EmptyState
          icon={NotebookPen}
          title={`Aucune évaluation dans « ${period.name} ».`}
          description="Chaque évaluation créée devient une colonne du carnet."
          action={creer ?? undefined}
        />
      ) : (
        <GrilleCarnet
          // Une évaluation créée, publiée ou modifiée repart d'une grille fraîche ;
          // la saisie non enregistrée est reprise de l'appareil.
          key={evaluations
            .map((e) => `${e.id}:${e.version}:${e.editable}`)
            .join(" ")}
          carnet={carnet}
        />
      )}
      <Sheet open={creation} onOpenChange={setCreation}>
        <SheetContent titre="Créer une évaluation">
          <FormulaireEvaluation
            coursInitial={carnet}
            surFin={() => setCreation(false)}
            surAnnulation={() => setCreation(false)}
          />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}

/** Sans cours choisi : ceux de l'enseignant, ou tous ceux de l'école. */
function ChoixDuCours() {
  const { annee } = useAnnee();
  const liste = useListe<Cours>(annee ? "/assessment/courses" : null, {
    parametres: { year_id: annee?.id },
  });
  return (
    <CorpsPage>
      <EntetePage titre="Carnet du cours" precision={annee?.name} />
      {annee ? (
        <TableauListe
          liste={liste}
          legende="Cours"
          entite={{ singulier: "cours", pluriel: "cours" }}
          recherche="Rechercher un cours ou une classe"
          cle={(cours) => cours.class_subject_id}
          href={(cours) =>
            `/enseignement/carnet?class_subject_id=${cours.class_subject_id}`
          }
          colonnes={[
            {
              cle: "subject",
              titre: "Cours",
              rendu: (cours) => (
                <span className="flex items-center gap-3">
                  <PastilleMatiere nom={cours.subject.name} />
                  <span className="min-w-0 break-words">
                    {cours.subject.name}
                  </span>
                </span>
              ),
            },
            {
              cle: "class",
              titre: "Classe",
              rendu: (cours) => cours.class.display_name,
            },
            {
              cle: "teacher",
              titre: "Enseignant",
              rendu: (cours) => cours.teacher?.display_name ?? "Sans enseignant",
            },
            {
              cle: "students",
              titre: "Élèves",
              alignement: "droite",
              mobile: "precision",
              rendu: (cours) => cours.student_count,
            },
          ]}
          vide={
            <EmptyState
              icon={NotebookPen}
              title="Aucun cours à montrer."
              description="Un cours apparaît ici quand la direction vous l'affecte."
            />
          }
        />
      ) : (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Le carnet s'ouvre dans une année active."
        />
      )}
    </CorpsPage>
  );
}

function CarnetDuCours({ cours }: { cours: string }) {
  const periode = useSearchParams().get("period_id") ?? undefined;
  const lecture = useLecture<Carnet>(`/assessment/courses/${cours}/gradebook`, {
    parametres: { period_id: periode },
    garderPrecedent: true,
  });
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Le carnet n'a pas pu être chargé."
      chargement={
        <CorpsPage>
          <EntetePage titre="Carnet du cours" />
          <SkeletonTable rows={10} columns={5} />
        </CorpsPage>
      }
    >
      {(carnet) => <ContenuCarnet carnet={carnet} />}
    </EtatLecture>
  );
}

export function EcranCarnet() {
  const cours = useSearchParams().get("class_subject_id");
  return cours ? <CarnetDuCours key={cours} cours={cours} /> : <ChoixDuCours />;
}

