"use client";

/** Notes d'une évaluation : saisie, publication, correction (US-11-03, 04). */

import * as React from "react";
import { useRouter } from "next/navigation";
import {
  Eye,
  EyeOff,
  Pencil,
  Table2,
  Trash2,
  TriangleAlert,
} from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { Registre } from "@/components/patterns/avancement";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { ChampRechercheListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { FeuilleNote } from "@/features/assessment/correction";
import { FormulaireEvaluation } from "@/features/assessment/formulaire-evaluation";
import {
  eleveCorrespond,
  GrilleSaisie,
} from "@/features/assessment/grille-saisie";
import { PastilleMatiere } from "@/features/assessment/matiere";
import { compter, enChamp } from "@/features/assessment/outils";
import { ABSENT, useSaisieNotes } from "@/features/assessment/saisie-notes";
import type {
  EleveRef,
  Evaluation,
  GrilleApi,
  NoteEleve,
} from "@/features/assessment/types";
import {
  BadgePubliee,
  DialoguesVisibilite,
  type ChangementVisibilite,
} from "@/features/assessment/visibilite";
import { BlocRepliable } from "@/features/eleves/champs-eleve";
import { useEcriture, useLecture, type ErreurApi } from "@/lib/api/requetes";
import { formatDate, formatDecimal, formatTime } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";

type ManquantesApi = {
  missing: { enrollment_id: string; student: EleveRef }[];
};

function manquantesDe(erreur: ErreurApi | null): EleveRef[] | null {
  if (erreur?.code !== "MARKS_MISSING") return null;
  const donnees = erreur.data as ManquantesApi | undefined;
  return donnees?.missing.map((ligne) => ligne.student) ?? [];
}

/**
 * Où en est la feuille de notes, sur la couleur de sa matière : une case par
 * élève, pleine quand la note est entrée, hachurée quand elle manque. Reste en
 * vue pendant la saisie.
 */
function PanneauNotes({
  matiere,
  entrees,
  total,
  absents,
  manquantes,
}: {
  matiere: string;
  entrees: number;
  total: number;
  absents: number;
  manquantes: number;
}) {
  return (
    <section
      aria-label="Avancement des notes"
      className={cn(
        "flex flex-col gap-4 rounded-xl p-5",
        APLATS[aplatMatiere(matiere)],
      )}
    >
      <div className="flex items-end justify-between gap-4 lg:flex-col lg:items-start lg:gap-0">
        <p className="text-small font-semibold">Notes entrées</p>
        <GrandChiffre>{`${entrees} sur ${total}`}</GrandChiffre>
      </div>
      <Registre
        fait={entrees}
        total={total}
        libelle={`${entrees} notes entrées sur ${total}`}
      />
      {absents + manquantes > 0 ? (
        <p className="text-small">
          {[
            absents > 0 ? `dont ${compter(absents, "absent")}` : null,
            manquantes > 0 ? compter(manquantes, "manquante") : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        </p>
      ) : null}
    </section>
  );
}

/** La feuille à gauche, son avancement à droite ; au téléphone, dessus. */
function FeuilleDeNotes({
  panneau,
  aide,
  children,
}: {
  panneau: React.ReactNode;
  aide?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className="grid items-start gap-x-12 gap-y-6 lg:grid-cols-[minmax(0,1fr)_17rem]">
      <aside className="flex flex-col gap-5 lg:sticky lg:top-20 lg:order-2">
        {panneau}
        {aide}
      </aside>
      <div className="min-w-0">{children}</div>
    </div>
  );
}

function Touche({ children }: { children: string }) {
  return (
    <kbd className="inline-flex h-6 min-w-6 items-center justify-center rounded-sm bg-survol px-1.5 font-sans text-micro font-semibold text-texte-1">
      {children}
    </kbd>
  );
}

/** Confirme la publication ; les notes manquantes se confirment à part. */
function Publication({
  evaluation,
  ouvert,
  surFermeture,
}: {
  evaluation: Evaluation;
  ouvert: boolean;
  surFermeture: () => void;
}) {
  const idVisible = React.useId();
  const [visible, setVisible] = React.useState(true);
  const publier = useEcriture<
    { accept_missing: boolean; visible_to_families?: false },
    Evaluation
  >({
    chemin: `/assessment/evaluations/${evaluation.id}/publish`,
    invalide: ["/assessment"],
    succes: ({ visible_to_families }) =>
      visible_to_families
        ? "Notes publiées. Les familles sont prévenues."
        : "Notes publiées pour le bulletin. Les familles ne les voient pas.",
    apresSucces: surFermeture,
  });
  const manquantes = manquantesDe(publier.error);
  const fermer = () => {
    publier.reset();
    surFermeture();
  };
  return (
    <ConfirmDialog
      open={ouvert}
      onOpenChange={(suite) => !suite && fermer()}
      title={
        manquantes
          ? `Publier avec ${compter(manquantes.length, "note manquante", "notes manquantes")} ?`
          : `Publier les notes de « ${evaluation.title} » ?`
      }
      description={
        manquantes ? (
          <>
            <p>
              {manquantes.length > 1
                ? "Ces élèves n'ont ni note ni absence. Leur note restera signalée comme manquante ; elle ne comptera pas pour zéro."
                : "Cet élève n'a ni note ni absence. Sa note restera signalée comme manquante ; elle ne comptera pas pour zéro."}
            </p>
            <ul className="max-h-48 list-disc overflow-y-auto pl-5 text-texte-1">
              {manquantes.map((eleve) => (
                <li key={eleve.id}>{eleve.display_name}</li>
              ))}
            </ul>
          </>
        ) : (
          <>
            <div
              className={cn(
                "flex flex-wrap items-baseline gap-x-2 rounded-lg px-4 py-3",
                APLATS[aplatMatiere(evaluation.subject.name)],
              )}
            >
              <GrandChiffre>{String(evaluation.entered_count)}</GrandChiffre>
              <span className="text-small font-semibold">
                {evaluation.entered_count > 1 ? "notes" : "note"} de{" "}
                {evaluation.subject.name}, {evaluation.class.display_name}
              </span>
            </div>
            <p>
              {visible
                ? "Les élèves et leurs familles pourront voir leur note. "
                : "Ces notes compteront au bulletin, sans que les familles les voient ni en soient prévenues. "}
              La saisie sera verrouillée : une correction demandera ensuite un
              motif.
            </p>
            <BlocRepliable titre="Plus d'options">
              <span className="flex items-start gap-3 text-small text-texte-1">
                <Checkbox
                  id={idVisible}
                  checked={visible}
                  onCheckedChange={(coche) => setVisible(coche === true)}
                  className="mt-0.5"
                />
                <label htmlFor={idVisible}>
                  Montrer ces notes aux familles dès maintenant
                </label>
              </span>
            </BlocRepliable>
          </>
        )
      }
      confirmLabel={manquantes ? "Publier quand même" : "Publier les notes"}
      loading={publier.isPending}
      loadingLabel="Publication…"
      error={
        publier.error && !manquantes ? publier.error.message : undefined
      }
      onConfirm={() =>
        publier.mutate({
          accept_missing: manquantes !== null,
          ...(visible ? {} : { visible_to_families: false }),
        })
      }
    />
  );
}

function Suppression({
  evaluation,
  ouvert,
  surFermeture,
}: {
  evaluation: Evaluation;
  ouvert: boolean;
  surFermeture: () => void;
}) {
  const router = useRouter();
  const supprimer = useEcriture<void>({
    methode: "DELETE",
    chemin: `/assessment/evaluations/${evaluation.id}`,
    corps: () => undefined,
    succes: "Évaluation supprimée.",
    invalide: ["/assessment/evaluations"],
    apresSucces: () => router.replace("/enseignement/evaluations"),
  });
  return (
    <ConfirmDialog
      open={ouvert}
      onOpenChange={(suite) => {
        if (suite) return;
        supprimer.reset();
        surFermeture();
      }}
      title={`Supprimer « ${evaluation.title} » ?`}
      description={
        <p>
          L&apos;évaluation disparaît définitivement. Elle ne peut être supprimée
          que si aucune note n&apos;y est saisie.
        </p>
      }
      confirmLabel="Supprimer l'évaluation"
      variant="destructive"
      loading={supprimer.isPending}
      loadingLabel="Suppression…"
      error={supprimer.error?.message}
      onConfirm={() => supprimer.mutate()}
    />
  );
}

function Saisie({
  grille,
  surSuspens,
}: {
  grille: GrilleApi;
  /** Prévient l'écran qu'une note affichée n'est pas celle de l'API. */
  surSuspens: (enSuspens: boolean) => void;
}) {
  const { evaluation } = grille;
  const saisie = useSaisieNotes(grille);
  const refGrille = React.useRef<HTMLDivElement>(null);
  const [recherche, setRecherche] = React.useState("");
  const { nonEnregistre } = saisie;
  useAvertissementSortie(nonEnregistre);
  React.useEffect(() => {
    surSuspens(nonEnregistre);
    return () => surSuspens(false);
  }, [nonEnregistre, surSuspens]);
  const lignes = grille.marks.filter((note) => note.enrolled);
  const saisies = lignes.filter((note) => {
    const ligne = saisie.lignes[note.enrollment_id];
    return ligne && ligne.texte !== "" && ligne.etat !== "invalide";
  }).length;
  const manquantes = lignes.filter(
    (note) =>
      !note.joined_after && saisie.lignes[note.enrollment_id]?.texte === "",
  ).length;
  const absents = lignes.filter(
    (note) => saisie.lignes[note.enrollment_id]?.texte === ABSENT,
  ).length;
  const etat = saisie.enEnvoi
    ? "Enregistrement…"
    : saisie.enAttente
      ? "Modifications non enregistrées"
      : saisie.enregistreA
        ? `Enregistré à ${formatTime(saisie.enregistreA)}`
        : null;
  const resume = [
    `${saisies} sur ${lignes.length}`,
    manquantes > 0 && evaluation.category.kind !== "remedial"
      ? compter(manquantes, "manquante")
      : null,
    saisie.conflits > 0 ? compter(saisie.conflits, "conflit") : null,
    saisie.invalides > 0
      ? compter(saisie.invalides, "note à corriger", "notes à corriger")
      : null,
    etat,
  ].filter(Boolean);

  function enregistrer() {
    void saisie.enregistrer();
    if (saisie.invalides === 0) return;
    // Une note refusée ne part pas : on y ramène. Elle peut être hors de l'écran, ou
    // écartée par la recherche.
    const invalide = lignes.find(
      (note) =>
        saisie.lignes[note.enrollment_id]?.etat === "invalide" &&
        !eleveCorrespond(note.student, recherche),
    );
    if (invalide) setRecherche("");
    window.setTimeout(() => {
      const aCorriger = refGrille.current?.querySelector<HTMLInputElement>(
        "input[data-note][aria-invalid=true]",
      );
      aCorriger?.scrollIntoView({ block: "center" });
      aCorriger?.focus({ preventScroll: true });
    });
  }

  return (
    <>
      {saisie.restaurees > 0 && saisie.enregistreA === null ? (
        <Alerte titre="Une saisie non enregistrée a été retrouvée.">
          {compter(saisie.restaurees, "note saisie", "notes saisies")} sur cet
          appareil {saisie.restaurees > 1 ? "sont reprises" : "est reprise"} et
          en cours d&apos;enregistrement.
        </Alerte>
      ) : null}
      {saisie.erreur ? (
        saisie.erreur.definitive ? (
          <AlerteErreur
            titre={saisie.erreur.message}
            requestId={saisie.erreur.requestId}
          />
        ) : (
          <Alerte ton="attention" titre="Des notes ne sont pas encore enregistrées.">
            {saisie.erreur.message}
          </Alerte>
        )
      ) : null}
      <FeuilleDeNotes
        panneau={
          <PanneauNotes
            matiere={evaluation.subject.name}
            entrees={saisies}
            total={lignes.length}
            absents={absents}
            manquantes={
              evaluation.category.kind === "remedial" ? 0 : manquantes
            }
          />
        }
        aide={
          // Un doigt n'a pas de clavier ; un écran agrandi, si.
          <p className="text-caption leading-7 text-texte-2 pointer-coarse:hidden">
            Au clavier : <Touche>Entrée</Touche> ou <Touche>↓</Touche> passe à
            l&apos;élève suivant, <Touche>A</Touche> note une absence,{" "}
            <Touche>Échap</Touche> revient à la valeur enregistrée. Une colonne
            copiée d&apos;un tableur se colle d&apos;un coup.
          </p>
        }
      >
        <div ref={refGrille} className="flex flex-col gap-3">
          <ChampRechercheListe
            valeur={recherche}
            surChangement={setRecherche}
            invite="Rechercher un élève"
          />
          <GrilleSaisie
            legende={`Notes de ${evaluation.title}, ${evaluation.subject.name}`}
            maximum={Number(evaluation.max_score)}
            notes={grille.marks}
            saisie={saisie}
            recherche={recherche}
          />
        </div>
      </FeuilleDeNotes>
      <BarreActions resume={resume.join(" · ")}>
        <Button
          variant="secondary"
          disabled={!nonEnregistre || saisie.enEnvoi}
          onClick={enregistrer}
        >
          Enregistrer maintenant
        </Button>
      </BarreActions>
    </>
  );
}

function EtatNote({ note }: { note: NoteEleve }) {
  if (!note.is_absent && note.score === null) {
    return (
      <Statut ton="warning" icone={TriangleAlert}>
        Manquante
      </Statut>
    );
  }
  return (
    <Statut>{note.status === "corrected" ? "Corrigée" : "Publiée"}</Statut>
  );
}

function Consultation({
  grille,
  surNote,
}: {
  grille: GrilleApi;
  surNote: (note: NoteEleve) => void;
}) {
  const { evaluation } = grille;
  const publiee = evaluation.status === "published";
  const commentees = grille.marks.some((note) => note.comment);
  return (
    <FeuilleDeNotes
      panneau={
        <PanneauNotes
          matiere={evaluation.subject.name}
          entrees={evaluation.entered_count}
          total={evaluation.student_count}
          absents={evaluation.absent_count}
          manquantes={evaluation.missing_count}
        />
      }
    >
      <Tableau
        legende={`Notes de ${evaluation.title}`}
        lignes={grille.marks}
        cle={(note) => note.enrollment_id}
        colonnes={[
          {
            cle: "eleve",
            titre: "Élève",
            rendu: (note) => (
              <span className="flex items-center gap-3">
                <Initiales nom={note.student.display_name} />
                <span className="min-w-0 font-medium break-words">
                  {note.student.display_name}
                </span>
              </span>
            ),
          },
          {
            cle: "matricule",
            titre: "Matricule",
            secondaire: true,
            rendu: (note) => note.student.matricule,
          },
          {
            cle: "note",
            titre: `Note / ${formatDecimal(evaluation.max_score)}`,
            alignement: "droite",
            mobile: "valeur",
            rendu: (note) =>
              note.is_absent ? (
                "Absent"
              ) : (
                <span className="text-headline font-semibold">
                  {enChamp(note.score) || "—"}
                </span>
              ),
          },
          ...(commentees
            ? [
                {
                  cle: "commentaire",
                  titre: "Commentaire",
                  className: "max-w-70 pl-6 break-words",
                  rendu: (note: NoteEleve) => note.comment ?? "—",
                },
              ]
            : []),
          {
            cle: "etat",
            titre: "État",
            className: "pl-6",
            rendu: (note) =>
              publiee ? (
                <EtatNote note={note} />
              ) : (
                <Statut>
                  {note.score === null && !note.is_absent ? "Non saisie" : "Saisie"}
                </Statut>
              ),
          },
        ]}
        actions={
          publiee
            ? (note) =>
                note.mark_id ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    aria-label={`${grille.can_correct ? "Corriger" : "Voir"} la note de ${note.student.display_name}`}
                    onClick={() => surNote(note)}
                  >
                    {grille.can_correct ? "Corriger" : "Détail"}
                  </Button>
                ) : null
            : undefined
        }
      />
    </FeuilleDeNotes>
  );
}

function ContenuEvaluation({ grille }: { grille: GrilleApi }) {
  const { evaluation } = grille;
  const { peut } = usePermissions();
  const [dialogue, setDialogue] = React.useState<
    "publier" | "modifier" | "supprimer" | null
  >(null);
  const [visibilite, setVisibilite] =
    React.useState<ChangementVisibilite>(null);
  const [note, setNote] = React.useState<NoteEleve | null>(null);
  const [avenant, setAvenant] = React.useState<string | null>(null);
  const [enSuspens, setEnSuspens] = React.useState(false);
  const [retenue, setRetenue] = React.useState(false);
  const publiee = evaluation.status === "published";
  const fermer = () => setDialogue(null);
  const modifiable = grille.editable && peut("exam.update");
  const vide = grille.marks.length === 0;

  return (
    <CorpsPage>
      <EntetePage
        titre={evaluation.title}
        precision={evaluation.class.display_name}
        avant={
          <PastilleMatiere
            nom={evaluation.subject.name}
            taille="lg"
            className="max-md:hidden"
          />
        }
        contexte={[
          evaluation.subject.name,
          evaluation.period.name,
          evaluation.category.name,
          formatDate(evaluation.evaluation_date),
          `sur ${formatDecimal(evaluation.max_score)}`,
          publiee ? (
            <BadgePubliee key="statut" evaluation={evaluation} />
          ) : (
            "En cours de saisie"
          ),
        ]}
        actions={
          <>
            {!publiee && peut("grade.publish") && !vide ? (
              <Button
                onClick={() => {
                  setRetenue(enSuspens);
                  if (!enSuspens) setDialogue("publier");
                }}
              >
                Publier les notes
              </Button>
            ) : null}
            <MenuActions
              contour
              libelle="Autres actions sur l'évaluation"
              actions={[
                {
                  libelle: "Carnet du cours",
                  icone: Table2,
                  href: `/enseignement/carnet?class_subject_id=${evaluation.class_subject_id}&period_id=${evaluation.period.id}`,
                },
                publiee &&
                  peut("grade.publish") &&
                  evaluation.visible_to_families && {
                    libelle: "Masquer aux familles",
                    icone: EyeOff,
                    surChoix: () => setVisibilite("masquer"),
                  },
                publiee &&
                  peut("grade.publish") &&
                  !evaluation.visible_to_families && {
                    libelle: "Publier de nouveau",
                    icone: Eye,
                    surChoix: () => setVisibilite("montrer"),
                  },
                modifiable && {
                  libelle: "Modifier l'évaluation",
                  icone: Pencil,
                  surChoix: () => setDialogue("modifier"),
                },
                modifiable && {
                  libelle: "Supprimer l'évaluation",
                  icone: Trash2,
                  destructive: true,
                  surChoix: () => setDialogue("supprimer"),
                },
              ]}
            />
          </>
        }
      />
      {publiee && !evaluation.visible_to_families ? (
        <Alerte titre="Ces notes comptent au bulletin, mais les familles ne les voient pas.">
          {evaluation.hidden_reason
            ? `Motif : ${evaluation.hidden_reason}`
            : "Elles ont été publiées sans être montrées."}
        </Alerte>
      ) : null}
      {grille.lock_reason ? (
        <Alerte titre={grille.lock_reason} />
      ) : null}
      {retenue && enSuspens ? (
        <Alerte
          ton="attention"
          titre="Une note affichée n'est pas encore enregistrée."
        >
          Corrigez la ligne signalée ou attendez l&apos;enregistrement, puis
          publiez.
        </Alerte>
      ) : null}
      {!publiee && grille.editable && !peut("grade.publish") && !vide ? (
        <p className="text-small text-texte-2">
          Les familles ne voient pas encore ces notes. La direction les publie
          une fois la saisie terminée.
        </p>
      ) : null}
      {avenant ? (
        <Alerte
          ton="attention"
          titre={`Le bulletin publié de ${avenant} n'est pas modifié.`}
        >
          Un bulletin publié se corrige par un avenant, depuis Bulletins.
        </Alerte>
      ) : null}
      {vide ? (
        <EmptyState
          title="Aucun élève n'est inscrit dans cette classe."
          description="Les notes se saisissent dès qu'un élève y est inscrit."
        />
      ) : grille.editable ? (
        <Saisie
          // Un barème ou une période modifiés repartent d'une grille fraîche ;
          // la saisie non enregistrée est reprise de l'appareil.
          key={`${evaluation.version}`}
          grille={grille}
          surSuspens={setEnSuspens}
        />
      ) : (
        <Consultation grille={grille} surNote={setNote} />
      )}

      <Publication
        evaluation={evaluation}
        ouvert={dialogue === "publier"}
        surFermeture={fermer}
      />
      <DialoguesVisibilite
        evaluation={evaluation}
        geste={visibilite}
        surFermeture={() => setVisibilite(null)}
      />
      <Suppression
        evaluation={evaluation}
        ouvert={dialogue === "supprimer"}
        surFermeture={fermer}
      />
      <Sheet
        open={dialogue === "modifier"}
        onOpenChange={(ouvert) => !ouvert && fermer()}
      >
        <SheetContent titre="Modifier l'évaluation">
          <FormulaireEvaluation
            evaluation={evaluation}
            surFin={fermer}
            surAnnulation={fermer}
          />
        </SheetContent>
      </Sheet>
      <FeuilleNote
        evaluation={evaluation}
        note={note}
        corrigeable={grille.can_correct}
        surFermeture={() => setNote(null)}
        surBulletinPublie={setAvenant}
      />
    </CorpsPage>
  );
}

export function EcranEvaluation({ id }: { id: string }) {
  const lecture = useLecture<GrilleApi>(`/assessment/evaluations/${id}/marks`);
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="L'évaluation n'a pas pu être chargée."
      chargement={
        <CorpsPage>
          <EntetePage titre="Notes" />
          <SkeletonTable rows={10} columns={3} />
        </CorpsPage>
      }
    >
      {(grille) => <ContenuEvaluation key={id} grille={grille} />}
    </EtatLecture>
  );
}
