"use client";

/** Notes publiées d'une année, par matière (UX-PAR-02). */

import * as React from "react";
import { NotebookPen } from "lucide-react";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SqueletteAplats, Valeur } from "@/features/famille/ligne";
import { SelecteurNatif } from "@/features/famille/selecteur-natif";
import {
  FRAICHEUR,
  formatDateSimple,
  formatNote,
} from "@/features/famille/textes";
import type { Note, NotesEnfant } from "@/features/famille/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDecimal } from "@/lib/format";
import { cn } from "@/lib/utils";

const TOUTES = "";

/** Une évaluation : ce qu'elle a donné, en chiffres puis en longueur. */
function Evaluation({ note }: { note: Note }) {
  const { score, max_score } = note;
  return (
    <li className="flex flex-col gap-2 border-t border-current/15 pt-3">
      <div className="flex flex-col">
        <div className="flex items-baseline justify-between gap-4">
          <span className="min-w-0 text-headline font-semibold break-words">
            {note.title}
          </span>
          {note.is_absent ? (
            <span className="shrink-0 text-headline font-semibold">Absent</span>
          ) : score === null ? (
            <span className="shrink-0 text-small font-medium">Non noté</span>
          ) : (
            <Valeur className="shrink-0 text-heading">
              {formatNote(score, max_score)}
            </Valeur>
          )}
        </div>
        <span className="text-caption">
          {formatDateSimple(note.date)} · {note.category.name}
        </span>
      </div>
      {score !== null && !note.is_absent ? (
        <Avancement
          fait={Number(score)}
          total={Number(max_score)}
          libelle={`${formatDecimal(score)} sur ${formatDecimal(max_score)}`}
          className="h-2.5"
        />
      ) : null}
      {note.comment ? (
        <p className="text-small font-medium">« {note.comment} »</p>
      ) : null}
    </li>
  );
}

/** Le cahier d'une matière, à sa couleur : la même qu'à l'emploi du temps. */
function CahierMatiere({
  matiere: { subject, coefficient, teacher, evaluations },
}: {
  matiere: NotesEnfant["subjects"][number];
}) {
  const id = React.useId();
  return (
    <section
      aria-labelledby={id}
      className={cn(
        "flex min-w-0 flex-col gap-4 rounded-xl p-5",
        APLATS[aplatMatiere(subject.name)],
      )}
    >
      <div className="flex flex-col gap-0.5">
        <h2 id={id} className="text-title font-semibold">
          {subject.name}
        </h2>
        <p className="text-caption">
          {[`Coefficient ${formatDecimal(coefficient)}`, teacher?.display_name]
            .filter(Boolean)
            .join(" · ")}
        </p>
      </div>
      <ul className="flex flex-col gap-3.5">
        {evaluations.map((note) => (
          <Evaluation key={note.id} note={note} />
        ))}
      </ul>
    </section>
  );
}

function ListeNotes({ donnees }: { donnees: NotesEnfant }) {
  const periodes = React.useMemo(() => {
    const utilisees = new Set(
      donnees.subjects.flatMap((matiere) =>
        matiere.evaluations.map((note) => note.period_id),
      ),
    );
    return donnees.periods.filter((periode) => utilisees.has(periode.id));
  }, [donnees]);
  // La période la plus récente : c'est elle qu'un parent vient voir.
  const [periode, setPeriode] = React.useState(
    () => periodes.at(-1)?.id ?? TOUTES,
  );
  // Un semestre réunit ses propres examens et les notes de ses périodes.
  const parents = new Map(
    donnees.periods.map(({ id, parent_period_id }) => [id, parent_period_id]),
  );
  const matieres = donnees.subjects
    .map((matiere) => ({
      ...matiere,
      evaluations: matiere.evaluations.filter(
        ({ period_id }) =>
          periode === TOUTES ||
          period_id === periode ||
          parents.get(period_id) === periode,
      ),
    }))
    .filter((matiere) => matiere.evaluations.length > 0);

  return (
    <div className="flex flex-col gap-6">
      {periodes.length > 1 ? (
        <SelecteurNatif
          libelle="Période"
          valeur={periode}
          surChangement={setPeriode}
          options={[
            ...periodes.map(({ id, name }) => ({ valeur: id, libelle: name })),
            { valeur: TOUTES, libelle: "Toute l'année" },
          ]}
        />
      ) : null}
      <div className="grid items-start gap-3 md:grid-cols-2 xl:grid-cols-3">
        {matieres.map((matiere) => (
          <CahierMatiere key={matiere.subject.id} matiere={matiere} />
        ))}
      </div>
    </div>
  );
}

export function NotesDeLEnfant({ eleveId }: { eleveId: string }) {
  const notes = useLecture<NotesEnfant>(`/family/children/${eleveId}/marks`, {
    fraicheur: FRAICHEUR,
  });
  return (
    <EtatLecture
      lecture={notes}
      titreErreur="Les notes n'ont pas pu être chargées."
      chargement={
        <SqueletteAplats
          nombre={6}
          className="h-44"
          libelle="Chargement des notes…"
        />
      }
      estVide={({ subjects }) => subjects.length === 0}
      vide={
        <EmptyState
          icon={NotebookPen}
          title="Aucune note n'est encore publiée."
          description="Les notes apparaissent ici dès que l'enseignant les publie."
        />
      }
    >
      {(donnees) => <ListeNotes donnees={donnees} />}
    </EtatLecture>
  );
}
