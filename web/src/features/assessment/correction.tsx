"use client";

/** Correction motivée d'une note publiée et historique (US-11-04). */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  enChamp,
  lireSaisie,
  memeDecimal,
} from "@/features/assessment/outils";
import type {
  Evaluation,
  Liste,
  NoteEleve,
  Revision,
} from "@/features/assessment/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDateHeure, formatDecimal } from "@/lib/format";

function schemaCorrection(maximum: number) {
  return z
    .object({
      score: z.string(),
      is_absent: z.boolean(),
      comment: z.string().trim().max(500, "500 caractères au maximum."),
      reason: texteRequis("Expliquez la correction.", 500).refine(
        (motif) => motif.length >= 5,
        "Expliquez la correction en cinq caractères au moins.",
      ),
    })
    .superRefine((valeurs, contexte) => {
      if (valeurs.is_absent) return;
      const saisie = lireSaisie(valeurs.score, maximum);
      if (saisie.type === "note") return;
      contexte.addIssue({
        code: "custom",
        path: ["score"],
        message:
          saisie.type === "invalide"
            ? saisie.message
            : "Indiquez la note corrigée, ou cochez « Absent ».",
      });
    })
    .transform((valeurs) => {
      const saisie = lireSaisie(valeurs.score, maximum);
      return {
        score:
          !valeurs.is_absent && saisie.type === "note" ? saisie.valeur : null,
        is_absent: valeurs.is_absent,
        comment: valeurs.comment,
        reason: valeurs.reason,
      };
    });
}

function valeurAffichee(score: string | null, absent: boolean): string {
  if (absent) return "absent";
  return score === null ? "sans note" : enChamp(score);
}

/** Ce qu'une correction a changé : la note, son commentaire, ou les deux. */
function Changements({ revision }: { revision: Revision }) {
  const note =
    revision.old_absent !== revision.new_absent ||
    !memeDecimal(revision.old_score, revision.new_score);
  const commentaire = revision.old_comment !== revision.new_comment;
  return (
    <>
      {note || !commentaire ? (
        <span className="text-texte-1 tabular">
          {valeurAffichee(revision.old_score, revision.old_absent)} →{" "}
          <strong>
            {valeurAffichee(revision.new_score, revision.new_absent)}
          </strong>
        </span>
      ) : null}
      {commentaire ? (
        <span className="break-words text-texte-1">
          Commentaire :{" "}
          {revision.old_comment ? `« ${revision.old_comment} »` : "aucun"} →{" "}
          <strong>
            {revision.new_comment ? `« ${revision.new_comment} »` : "aucun"}
          </strong>
        </span>
      ) : null}
    </>
  );
}

export function Historique({ noteId }: { noteId: string }) {
  const lecture = useLecture<Liste<Revision>>(
    `/assessment/marks/${noteId}/history`,
  );
  return (
    <EtatLecture
      lecture={lecture}
      chargement={<p className="text-small text-texte-2">Chargement…</p>}
      titreErreur="L'historique n'a pas pu être chargé."
      estVide={({ items }) => items.length === 0}
      vide={
        <p className="text-small text-texte-2">
          Cette note n&apos;a jamais été corrigée.
        </p>
      }
    >
      {({ items }) => (
        <ol className="flex flex-col">
          {items.map((revision) => (
            <li
              key={revision.id}
              className="flex flex-col gap-0.5 border-b border-separateur py-2.5 text-small last:border-b-0"
            >
              <Changements revision={revision} />
              <span className="text-texte-1">{revision.reason}</span>
              <span className="text-caption text-texte-2">
                {revision.changed_by.label ?? "Compte supprimé"},{" "}
                {formatDateHeure(revision.changed_at)}
              </span>
            </li>
          ))}
        </ol>
      )}
    </EtatLecture>
  );
}

function FormulaireCorrection({
  note,
  noteId,
  maximum,
  surFin,
}: {
  note: NoteEleve;
  noteId: string;
  maximum: number;
  surFin: (bulletins: number) => void;
}) {
  const schema = React.useMemo(() => schemaCorrection(maximum), [maximum]);
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      score: enChamp(note.score),
      is_absent: note.is_absent,
      comment: note.comment ?? "",
      reason: "",
    },
  });
  const corriger = useEcriture<
    z.output<typeof schema>,
    { published_report_cards: number; family_notified: boolean }
  >({
    chemin: `/assessment/marks/${noteId}/correct`,
    // Un commentaire que l'on n'a pas touché n'est pas renvoyé.
    corps: ({ comment, ...saisie }) => ({
      ...saisie,
      ...(comment === (note.comment ?? "") ? {} : { comment: comment || null }),
      version: note.version,
    }),
    invalide: ["/assessment"],
    succes: ({ family_notified }) =>
      family_notified
        ? "Note corrigée. La famille est prévenue."
        : "Note corrigée. Cette évaluation est masquée aux familles.",
    apresSucces: ({ published_report_cards }) =>
      surFin(published_report_cards),
  });
  const absent = useWatch({
    control: formulaire.control,
    name: "is_absent",
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={corriger.mutateAsync}>
      <p className="text-small text-texte-2">
        Note actuelle :{" "}
        <strong className="text-texte-1">
          {valeurAffichee(note.score, note.is_absent)}
        </strong>
      </p>
      <ChampTexte
        nom="score"
        libelle={`Note corrigée sur ${formatDecimal(maximum)}`}
        inputMode="decimal"
        desactive={absent}
        className="max-w-45"
      />
      <ChampCase nom="is_absent" libelle="Absent à cette évaluation" />
      <ChampTexte
        nom="comment"
        libelle="Commentaire (facultatif)"
        maxLength={500}
        aide="La famille le lit avec la note."
      />
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        maxLength={500}
        aide="Conservé dans l'historique avec votre nom."
      />
      <ActionsFormulaire
        libelle="Corriger la note"
        surAnnulation={() => surFin(0)}
      />
    </Formulaire>
  );
}

export function FeuilleNote({
  evaluation,
  note,
  corrigeable,
  surFermeture,
  surBulletinPublie,
}: {
  evaluation: Evaluation;
  note: NoteEleve | null;
  corrigeable: boolean;
  surFermeture: () => void;
  surBulletinPublie: (eleve: string) => void;
}) {
  const noteId = note?.mark_id ?? null;
  return (
    <Sheet open={note !== null} onOpenChange={(ouvert) => !ouvert && surFermeture()}>
      {note && noteId ? (
        <SheetContent
          titre={note.student.display_name}
          description={`${evaluation.title}, ${evaluation.subject.name}`}
        >
          <div className="flex flex-col gap-8">
            {corrigeable ? (
              <FormulaireCorrection
                key={note.version}
                note={note}
                noteId={noteId}
                maximum={Number(evaluation.max_score)}
                surFin={(bulletins) => {
                  if (bulletins > 0) surBulletinPublie(note.student.display_name);
                  surFermeture();
                }}
              />
            ) : (
              <Alerte titre="Cette note se consulte seulement.">
                Seuls l&apos;enseignant du cours et la direction peuvent la
                corriger.
              </Alerte>
            )}
            <section aria-label="Historique" className="flex flex-col gap-2">
              <h3 className="text-headline font-semibold">Historique</h3>
              <Historique noteId={noteId} />
            </section>
          </div>
        </SheetContent>
      ) : null}
    </Sheet>
  );
}
