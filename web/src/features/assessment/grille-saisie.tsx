"use client";

/**
 * Grille de saisie des notes au clavier (direction artistique § 8.6) : une
 * colonne de notes, aucune animation, l'état de chaque ligne à droite. Le
 * commentaire a sa colonne sur un grand écran, et se tape sous le nom ailleurs.
 */

import * as React from "react";
import {
  Check,
  CircleAlert,
  CircleDashed,
  LoaderCircle,
  MessageSquarePlus,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { correspond } from "@/features/academic/filtres-url";
import {
  ABSENT,
  type LigneSaisie,
  type SaisieNotes,
} from "@/features/assessment/saisie-notes";
import { enChamp, pourcentage } from "@/features/assessment/outils";
import type { NoteEleve } from "@/features/assessment/types";
import { formatDecimal } from "@/lib/format";
import { cn } from "@/lib/utils";

/** Interprète la frappe : « a » marque absent, un chiffre remplace « Abs ». */
export function interpreterFrappe(avant: string, saisi: string): string {
  if (/^\s*a$/i.test(saisi)) return ABSENT;
  if (avant !== ABSENT || saisi === ABSENT) return saisi;
  const reste = saisi.replace(/a|b|s/gi, "").trim();
  return reste;
}

function voisine(depuis: HTMLElement, pas: number): void {
  const cellules = Array.from(
    depuis
      .closest("table")
      ?.querySelectorAll<HTMLInputElement>("input[data-note]") ?? [],
  );
  const cible = cellules[cellules.indexOf(depuis as HTMLInputElement) + pas];
  if (!cible) return;
  cible.focus();
  cible.select();
}

export function EtatDeLigne({
  ligne,
  arriveApres,
}: {
  ligne: LigneSaisie;
  arriveApres: boolean;
}) {
  switch (ligne.etat) {
    case "enregistree":
      return (
        <span className="inline-flex items-center gap-1.5 text-texte-2">
          <Check aria-hidden="true" className="size-4 text-texte-3" />
          Enregistrée
        </span>
      );
    case "envoi":
      return (
        <span className="inline-flex items-center gap-1.5 text-texte-2">
          <LoaderCircle aria-hidden="true" className="size-4 text-texte-3" />
          Enregistrement…
        </span>
      );
    case "modifiee":
      return (
        <span className="inline-flex items-center gap-1.5 text-texte-2">
          <CircleDashed aria-hidden="true" className="size-4 text-texte-3" />
          Modifiée
        </span>
      );
    case "echec":
      return (
        <span className="inline-flex items-center gap-1.5 text-texte-1">
          <CircleAlert aria-hidden="true" className="size-4 text-alerte" />
          Non enregistrée
        </span>
      );
    case "invalide":
      return (
        <span className="inline-flex items-center gap-1.5 text-texte-1">
          <CircleAlert aria-hidden="true" className="size-4 text-danger" />
          À corriger
        </span>
      );
    case "conflit":
      return (
        <span className="inline-flex items-center gap-1.5 text-texte-1">
          <CircleAlert aria-hidden="true" className="size-4 text-alerte" />
          Deux valeurs
        </span>
      );
    default:
      return (
        <span className="text-texte-3">
          {arriveApres ? "Arrivé après l'évaluation" : "Manquante"}
        </span>
      );
  }
}

export function Conflit({
  ligne,
  nom,
  saisie,
}: {
  ligne: LigneSaisie;
  nom: string;
  saisie: Pick<SaisieNotes, "garderServeur" | "imposer">;
}) {
  const serveur = ligne.serveur;
  if (!serveur) return null;
  const autre = ligne.conflitDeCommentaire
    ? `« ${serveur.comment ?? "aucun commentaire"} »`
    : serveur.is_absent
      ? "absent"
      : serveur.score === null
        ? "aucune note"
        : enChamp(serveur.score);
  const mienne = ligne.conflitDeCommentaire
    ? `« ${ligne.commentaire.trim() || "aucun commentaire"} »`
    : ligne.texte === ABSENT
      ? "absent"
      : ligne.texte || "aucune note";
  return (
    <div
      role="alert"
      className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-caption text-texte-1"
    >
      <span>
        Quelqu&apos;un a enregistré <strong>{autre}</strong> pendant votre
        saisie.
      </span>
      <span className="flex flex-wrap gap-2">
        <Button
          variant="secondary"
          size="sm"
          aria-label={`Garder ${autre} pour ${nom}`}
          onClick={() => saisie.garderServeur(ligne.id)}
        >
          Garder {autre}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          aria-label={`Remplacer par ${mienne} pour ${nom}`}
          onClick={() => saisie.imposer(ligne.id)}
        >
          Remplacer par {mienne}
        </Button>
      </span>
    </div>
  );
}

const EN_TETE =
  "sticky top-13 z-10 h-10 border-b border-separateur bg-fond px-3 text-caption font-medium whitespace-nowrap text-texte-2";
const CELLULE = "px-3 py-2 align-top";

/** Le nom ou le matricule, sans accents ni casse. */
export function eleveCorrespond(
  eleve: { display_name: string; matricule: string },
  recherche: string,
): boolean {
  return correspond(`${eleve.display_name} ${eleve.matricule}`, recherche);
}

/** Une ligne libre, facultative ; la famille la lit avec la note. */
function ChampCommentaire({
  ligne,
  nom,
  note,
  saisie,
  ...reste
}: {
  ligne: LigneSaisie;
  nom: string;
  note: NoteEleve;
  saisie: SaisieNotes;
} & Pick<React.ComponentProps<"input">, "autoFocus" | "className">) {
  return (
    <Input
      type="text"
      autoComplete="off"
      maxLength={500}
      aria-label={`Commentaire pour ${nom}`}
      value={ligne.commentaire}
      readOnly={!note.enrolled || ligne.etat === "conflit"}
      onChange={(evenement) =>
        saisie.commenter(ligne.id, evenement.target.value)
      }
      {...reste}
    />
  );
}

/** Sous le nom, quand l'écran n'a pas la place d'une colonne. */
function CommentaireSousLeNom(
  props: Omit<React.ComponentProps<typeof ChampCommentaire>, "autoFocus">,
) {
  const { ligne, nom, note } = props;
  const [ouvert, setOuvert] = React.useState(false);
  if (!note.enrolled && !ligne.commentaire) return null;
  return (
    <span className="block pt-1.5 xl:hidden">
      {ouvert ? (
        <ChampCommentaire {...props} autoFocus />
      ) : (
        <button
          type="button"
          onClick={() => setOuvert(true)}
          className="inline-flex min-h-8 max-w-full items-center gap-1.5 rounded-md text-left text-caption font-medium text-texte-2 hover:text-texte-1 pointer-coarse:min-h-11"
        >
          <MessageSquarePlus aria-hidden="true" className="size-4 shrink-0" />
          <span className="min-w-0 break-words">
            {ligne.commentaire || "Commenter"}
          </span>
          <span className="sr-only">, {nom}</span>
        </button>
      )}
    </span>
  );
}

export type GrilleSaisieProps = {
  legende: string;
  maximum: number;
  notes: readonly NoteEleve[];
  saisie: SaisieNotes;
  /** Ne montre que les élèves qui correspondent ; la saisie des autres reste. */
  recherche?: string;
};

export function GrilleSaisie({
  legende,
  maximum,
  notes,
  saisie,
  recherche = "",
}: GrilleSaisieProps) {
  const prefixe = React.useId();
  const bareme = formatDecimal(maximum);
  // Chacun garde son numéro d'ordre dans la classe.
  const visibles = notes
    .map((note, rang) => ({ note, numero: rang + 1 }))
    .filter(({ note }) => eleveCorrespond(note.student, recherche));
  // Une case cochée par erreur ne doit pas coûter la note qu'elle remplace.
  const avantAbsence = React.useRef<Record<string, string>>({});

  function noterAbsence(ligne: LigneSaisie, absent: boolean) {
    if (absent) avantAbsence.current[ligne.id] = ligne.texte;
    saisie.saisir(
      ligne.id,
      absent ? ABSENT : (avantAbsence.current[ligne.id] ?? ""),
    );
  }

  function clavier(
    evenement: React.KeyboardEvent<HTMLInputElement>,
    id: string,
  ) {
    const { key, shiftKey, currentTarget } = evenement;
    if (key === "Escape") {
      saisie.annuler(id);
      return;
    }
    const pas =
      key === "ArrowDown" || (key === "Enter" && !shiftKey)
        ? 1
        : key === "ArrowUp" || (key === "Enter" && shiftKey)
          ? -1
          : 0;
    if (pas === 0) return;
    evenement.preventDefault();
    voisine(currentTarget, pas);
  }

  function coller(
    evenement: React.ClipboardEvent<HTMLInputElement>,
    index: number,
  ) {
    const valeurs = evenement.clipboardData
      .getData("text")
      .replace(/\r?\n$/, "")
      .split(/\r?\n/)
      .map((texte) => texte.split("\t")[0]!.trim());
    if (valeurs.length < 2) return;
    evenement.preventDefault();
    const cibles = visibles
      .slice(index)
      .filter(({ note }) => note.enrolled)
      .map(({ note }) => saisie.lignes[note.enrollment_id]);
    valeurs.slice(0, cibles.length).forEach((valeur, rang) => {
      const cible = cibles[rang];
      if (cible) saisie.saisir(cible.id, interpreterFrappe("", valeur));
    });
  }

  if (visibles.length === 0) {
    return (
      <p role="status" className="py-6 text-small text-texte-2">
        Aucun élève ne correspond à « {recherche.trim()} ».
      </p>
    );
  }

  return (
    // Le texte s'aligne sur le titre ; la ligne en cours déborde de 12 px.
    <table className="-mx-3 w-[calc(100%+1.5rem)] border-separate border-spacing-0 text-small">
      <caption className="sr-only">
        {legende}. Entrée ou flèche bas passe à l&apos;élève suivant, Maj et
        Entrée ou flèche haut au précédent. Tapez A pour un élève absent, Échap
        pour revenir à la valeur enregistrée.
      </caption>
      <thead>
        <tr className="text-left">
          <th
            scope="col"
            className={cn(
              EN_TETE,
              "hidden w-12 md:table-cell xl:hidden 2xl:table-cell",
            )}
          >
            N°
          </th>
          <th scope="col" className={EN_TETE}>
            Élève
          </th>
          <th scope="col" className={cn(EN_TETE, "w-32 text-right")}>
            Note / {bareme}
          </th>
          <th scope="col" className={cn(EN_TETE, "w-16 text-center md:w-24")}>
            Absent
          </th>
          <th scope="col" className={cn(EN_TETE, "hidden w-52 xl:table-cell")}>
            Commentaire
          </th>
          <th
            scope="col"
            className={cn(EN_TETE, "hidden w-52 md:table-cell xl:w-40")}
          >
            État
          </th>
        </tr>
      </thead>
      <tbody>
        {visibles.map(({ note, numero }, index) => {
          const nom = note.student.display_name;
          const ligne = saisie.lignes[note.enrollment_id];
          if (!ligne) return null;
          const idErreur = `${prefixe}${ligne.id}-erreur`;
          const invalide = ligne.etat === "invalide";
          const manquante = note.enrolled && ligne.texte === "";
          return (
            <tr
              key={note.enrollment_id}
              // La ligne où l'on tape se voit d'un coup d'œil, sans mouvement.
              className="group/ligne *:border-separateur not-last:*:border-b focus-within:*:border-transparent focus-within:*:bg-selection"
            >
              <td
                className={cn(
                  CELLULE,
                  "hidden pt-5 text-texte-3 tabular group-focus-within/ligne:rounded-l-lg md:table-cell xl:hidden 2xl:table-cell",
                )}
              >
                {numero}
              </td>
              <th
                scope="row"
                className={cn(
                  CELLULE,
                  "text-left font-normal max-md:group-focus-within/ligne:rounded-l-lg xl:max-2xl:group-focus-within/ligne:rounded-l-lg",
                )}
              >
                <span className="block text-body font-medium break-words text-texte-1">
                  {nom}
                </span>
                <span className="block text-caption text-texte-2 tabular">
                  {/* Sans colonne pour lui, le numéro d'ordre reste lisible. */}
                  <span aria-hidden="true" className="hidden xl:max-2xl:inline">
                    {numero} ·{" "}
                  </span>
                  {note.student.matricule}
                </span>
                {note.remedial_closed_at !== null ? (
                  <span className="block text-caption font-medium text-alerte">
                    Pas de repêchage à {pourcentage(note.remedial_closed_at)} :
                    une note ici ne compterait pas.
                  </span>
                ) : null}
                {invalide ? (
                  <span
                    id={idErreur}
                    role="alert"
                    className="block text-caption font-medium text-danger"
                  >
                    {ligne.erreur}
                  </span>
                ) : null}
                {ligne.etat === "conflit" ? (
                  <Conflit ligne={ligne} nom={nom} saisie={saisie} />
                ) : null}
                <span className="block pt-0.5 text-caption md:hidden">
                  {note.enrolled ? (
                    <EtatDeLigne ligne={ligne} arriveApres={note.joined_after} />
                  ) : (
                    <span className="text-texte-3">
                      N&apos;est plus dans la classe
                    </span>
                  )}
                </span>
                <CommentaireSousLeNom
                  ligne={ligne}
                  nom={nom}
                  note={note}
                  saisie={saisie}
                />
              </th>
              <td className={cn(CELLULE, "text-right")}>
                <span className="relative inline-flex rounded-md bg-fond">
                  {manquante ? (
                    // Une note manquante est hachurée, comme partout ailleurs.
                    <span
                      aria-hidden="true"
                      className="hachure absolute inset-0 rounded-md text-texte-3 opacity-35"
                    />
                  ) : null}
                  <input
                    data-note=""
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    enterKeyHint="next"
                    aria-label={`Note de ${nom} sur ${bareme}`}
                    aria-invalid={invalide || undefined}
                    aria-describedby={invalide ? idErreur : undefined}
                    value={ligne.texte}
                    readOnly={!note.enrolled || ligne.etat === "conflit"}
                    onChange={(evenement) =>
                      saisie.saisir(
                        ligne.id,
                        interpreterFrappe(ligne.texte, evenement.target.value),
                      )
                    }
                    onBlur={() => saisie.mettreEnForme(ligne.id)}
                    onKeyDown={(evenement) => clavier(evenement, ligne.id)}
                    onPaste={(evenement) => coller(evenement, index)}
                    onFocus={(evenement) => evenement.target.select()}
                    className={cn(
                      "relative h-12 w-22 rounded-md border border-bordure-champ px-3 text-right text-headline font-semibold tabular focus-visible:border-action focus-visible:bg-fond focus-visible:outline-2 focus-visible:-outline-offset-1 md:h-11 md:w-24 pointer-coarse:h-12",
                      "read-only:border-separateur read-only:bg-structure read-only:font-normal read-only:text-texte-2",
                      "aria-invalid:border-danger aria-invalid:bg-danger-fond aria-invalid:text-danger",
                    )}
                  />
                </span>
              </td>
              <td
                className={cn(
                  CELLULE,
                  "text-center max-md:group-focus-within/ligne:rounded-r-lg",
                )}
              >
                {/* Un pavé numérique n'a pas de « A ». Au clavier, la touche
                    suffit : Tab va d'une note à l'autre. */}
                <span className="inline-flex h-12 items-center md:h-11 pointer-coarse:h-12">
                  <Checkbox
                    tabIndex={-1}
                    aria-label={`${nom} absent`}
                    checked={ligne.texte === ABSENT}
                    disabled={!note.enrolled || ligne.etat === "conflit"}
                    onCheckedChange={(coche) =>
                      noterAbsence(ligne, coche === true)
                    }
                  />
                </span>
              </td>
              <td className={cn(CELLULE, "hidden xl:table-cell")}>
                <ChampCommentaire
                  ligne={ligne}
                  nom={nom}
                  note={note}
                  saisie={saisie}
                  className="h-11"
                />
              </td>
              <td
                className={cn(
                  CELLULE,
                  "hidden pt-5 group-focus-within/ligne:rounded-r-lg md:table-cell",
                )}
              >
                {note.enrolled ? (
                  <EtatDeLigne ligne={ligne} arriveApres={note.joined_after} />
                ) : (
                  <span className="text-texte-3">
                    N&apos;est plus dans la classe
                  </span>
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
