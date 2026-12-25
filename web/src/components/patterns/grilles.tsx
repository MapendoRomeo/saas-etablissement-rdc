"use client";

/**
 * Grilles de saisie au clavier (direction artistique § 8.6) : notes et
 * présences. Aucune animation, aucune valeur présélectionnée. La grille ne fait
 * que saisir ; enregistrement et règles restent à l'écran et à l'API.
 */

import * as React from "react";
import {
  ChoixSegmente,
  type SegmentChoix,
} from "@/components/patterns/choix-segmente";
import { Checkbox } from "@/components/ui/checkbox";
import { getGradeError } from "@/lib/format";
import { cn } from "@/lib/utils";

/** Déplace le focus de `pas` lignes dans la même colonne de la grille. */
function allerLigne(depuis: HTMLElement, pas: number): boolean {
  const grille = depuis.closest("[data-grille]");
  const colonne = depuis.dataset.colonne;
  if (!grille || !colonne) return false;
  const cellules = Array.from(
    grille.querySelectorAll<HTMLElement>(
      `[data-colonne="${colonne}"]:not(:disabled)`,
    ),
  );
  const cible = cellules[cellules.indexOf(depuis) + pas];
  if (!cible) return false;
  cible.focus();
  if (cible instanceof HTMLInputElement) cible.select();
  return true;
}

export type LigneNote = {
  id: string;
  nom: string;
  /** Matricule ou précision sous le nom. */
  detail?: string;
  /** Texte saisi, ex. « 14,5 » ; vide si la note manque. */
  valeur: string;
  absent: boolean;
  /** Refus de l'API pour cette ligne ; la saisie reste affichée. */
  erreur?: string;
  /** Déjà publiée : se corrige ailleurs, avec un motif. */
  verrouillee?: boolean;
  /** État après la saisie, ex. « Publiée », « Conflit ». */
  etat?: React.ReactNode;
};

export type GrilleNotesProps = {
  /** Décrit la grille, ex. « Notes d'Algèbre, Interrogation 2 ». */
  legende: string;
  lignes: readonly LigneNote[];
  bareme?: number;
  surSaisie: (
    id: string,
    saisie: { valeur: string; absent: boolean },
  ) => void;
  lectureSeule?: boolean;
  className?: string;
};

/**
 * Notes d'une évaluation. Entrée ou ↓ : élève suivant ; Maj+Entrée ou ↑ :
 * précédent. Coller une colonne copiée d'un tableur remplit les lignes
 * suivantes.
 */
export function GrilleNotes({
  legende,
  lignes,
  bareme = 20,
  surSaisie,
  lectureSeule = false,
  className,
}: GrilleNotesProps) {
  const prefixe = React.useId();

  function clavier(evenement: React.KeyboardEvent<HTMLInputElement>) {
    const { key, shiftKey, currentTarget } = evenement;
    const pas =
      key === "ArrowDown" || (key === "Enter" && !shiftKey)
        ? 1
        : key === "ArrowUp" || (key === "Enter" && shiftKey)
          ? -1
          : 0;
    if (pas === 0) return;
    // Entrée ne doit pas soumettre un formulaire englobant.
    evenement.preventDefault();
    allerLigne(currentTarget, pas);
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
    const cibles = lignes.slice(index).filter((ligne) => !ligne.verrouillee);
    valeurs.slice(0, cibles.length).forEach((valeur, rang) => {
      surSaisie(cibles[rang]!.id, { valeur, absent: false });
    });
  }

  return (
    <table
      data-grille="notes"
      className={cn("w-full max-w-3xl border-collapse text-small", className)}
    >
      <caption className="sr-only">
        {legende}. Entrée passe à l&apos;élève suivant, Maj et Entrée au
        précédent.
      </caption>
      <thead>
        <tr className="text-left text-caption text-texte-2 *:font-medium">
          <th
            scope="col"
            className="sticky top-(--hauteur-barre-outils) z-10 hidden h-9 w-10 border-b border-separateur bg-fond md:table-cell"
          >
            N°
          </th>
          <th
            scope="col"
            className="sticky top-(--hauteur-barre-outils) z-10 h-9 border-b border-separateur bg-fond pr-4"
          >
            Élève
          </th>
          <th
            scope="col"
            className="sticky top-(--hauteur-barre-outils) z-10 h-9 w-24 border-b border-separateur bg-fond text-right"
          >
            Note / {bareme}
          </th>
          <th
            scope="col"
            className="sticky top-(--hauteur-barre-outils) z-10 h-9 w-20 border-b border-separateur bg-fond text-center"
          >
            Absent
          </th>
          <th
            scope="col"
            className="sticky top-(--hauteur-barre-outils) z-10 hidden h-9 w-36 border-b border-separateur bg-fond pl-4 md:table-cell"
          >
            État
          </th>
        </tr>
      </thead>
      <tbody>
        {lignes.map((ligne, index) => {
          const fige = lectureSeule || ligne.verrouillee === true;
          const erreur =
            ligne.erreur ??
            (ligne.absent ? null : getGradeError(ligne.valeur, bareme));
          const idErreur = `${prefixe}${ligne.id}-erreur`;
          const etat =
            ligne.etat ??
            (ligne.absent || ligne.valeur.trim() !== "" ? null : (
              <span className="text-texte-3">Manquante</span>
            ));
          return (
            <tr
              key={ligne.id}
              className="border-b border-separateur last:border-b-0"
            >
              <td className="hidden text-texte-3 tabular md:table-cell">
                {index + 1}
              </td>
              <th scope="row" className="py-1.5 pr-4 text-left font-normal">
                <span className="block font-medium text-texte-1">
                  {ligne.nom}
                </span>
                {ligne.detail ? (
                  <span className="block text-caption text-texte-2">
                    {ligne.detail}
                  </span>
                ) : null}
                {erreur ? (
                  <span
                    id={idErreur}
                    role="alert"
                    className="block text-caption text-danger"
                  >
                    {erreur}
                  </span>
                ) : null}
              </th>
              <td className="py-1.5 text-right">
                <input
                  data-colonne="note"
                  type="text"
                  inputMode="decimal"
                  autoComplete="off"
                  aria-label={`Note de ${ligne.nom} sur ${bareme}`}
                  aria-invalid={erreur ? true : undefined}
                  aria-describedby={erreur ? idErreur : undefined}
                  value={ligne.absent ? "" : ligne.valeur}
                  disabled={fige || ligne.absent}
                  onChange={(evenement) =>
                    surSaisie(ligne.id, {
                      valeur: evenement.target.value,
                      absent: false,
                    })
                  }
                  onKeyDown={clavier}
                  onPaste={(evenement) => coller(evenement, index)}
                  onFocus={(evenement) => evenement.target.select()}
                  className="h-11 w-20 rounded-md border border-bordure-champ bg-fond px-3 text-right text-body font-semibold tabular focus-visible:border-action focus-visible:shadow-[0_0_0_4px_var(--selection)] focus-visible:outline-2 focus-visible:-outline-offset-1 disabled:border-transparent disabled:bg-structure disabled:text-texte-2 aria-invalid:border-danger aria-invalid:bg-danger-fond aria-invalid:text-danger md:h-9 md:w-24 md:text-small pointer-coarse:h-11"
                />
              </td>
              <td className="py-1.5 text-center align-middle">
                <Checkbox
                  aria-label={`${ligne.nom} absent`}
                  checked={ligne.absent}
                  disabled={fige}
                  onCheckedChange={(coche) =>
                    surSaisie(ligne.id, {
                      valeur: ligne.valeur,
                      absent: coche === true,
                    })
                  }
                  className="align-middle"
                />
              </td>
              <td className="hidden pl-4 md:table-cell">{etat}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export type OptionPresence = SegmentChoix & {
  court: string;
  /** Touche qui choisit l'option et passe à l'élève suivant. */
  touche: string;
};

/** Statuts d'un appel (`attendance_records.status`), dans l'ordre d'affichage. */
export const OPTIONS_PRESENCE: readonly OptionPresence[] = [
  {
    valeur: "present",
    libelle: "Présent",
    court: "P",
    touche: "p",
    ton: "success",
  },
  { valeur: "absent", libelle: "Absent", court: "A", touche: "a", ton: "danger" },
  { valeur: "late", libelle: "Retard", court: "R", touche: "r", ton: "warning" },
  {
    valeur: "absent_justified",
    libelle: "Justifié",
    court: "J",
    touche: "j",
    ton: "info",
  },
];

export type LignePresence = {
  id: string;
  nom: string;
  detail?: string;
  /** `null` tant que rien n'est choisi : jamais « présent » par défaut. */
  valeur: string | null;
  erreur?: string;
  /** Complément sous la ligne, ex. la durée d'un retard. */
  complement?: React.ReactNode;
};

export type GrillePresencesProps = {
  legende: string;
  lignes: readonly LignePresence[];
  options?: readonly OptionPresence[];
  surChoix: (id: string, valeur: string) => void;
  lectureSeule?: boolean;
  className?: string;
};

/**
 * Appel d'une classe. Au clavier : la lettre de l'option la choisit et passe à
 * l'élève suivant ; ↑ et ↓ changent d'élève, ← et → d'option.
 */
export function GrillePresences({
  legende,
  lignes,
  options = OPTIONS_PRESENCE,
  surChoix,
  lectureSeule = false,
  className,
}: GrillePresencesProps) {
  function versEleve(groupe: HTMLElement, pas: number) {
    const groupes = Array.from(
      groupe
        .closest("[data-grille]")
        ?.querySelectorAll<HTMLElement>('[role="radiogroup"]') ?? [],
    );
    const cible = groupes[groupes.indexOf(groupe) + pas];
    const radio =
      cible?.querySelector<HTMLInputElement>("input:checked") ??
      cible?.querySelector<HTMLInputElement>("input");
    radio?.focus();
  }

  function clavier(
    evenement: React.KeyboardEvent<HTMLDivElement>,
    ligne: LignePresence,
  ) {
    if (evenement.ctrlKey || evenement.metaKey || evenement.altKey) return;
    if (evenement.key === "ArrowDown" || evenement.key === "ArrowUp") {
      evenement.preventDefault();
      versEleve(evenement.currentTarget, evenement.key === "ArrowDown" ? 1 : -1);
      return;
    }
    const option = options.find(
      (element) => element.touche === evenement.key.toLowerCase(),
    );
    if (option && !lectureSeule) {
      evenement.preventDefault();
      surChoix(ligne.id, option.valeur);
      versEleve(evenement.currentTarget, 1);
    }
  }

  return (
    <div data-grille="presences" className={className}>
      <p className="pb-2 text-caption text-texte-2 md:hidden">
        {options.map((o) => `${o.court} : ${o.libelle.toLowerCase()}`).join(" · ")}
      </p>
      <ul aria-label={legende} className="flex max-w-4xl flex-col">
        {lignes.map((ligne) => (
          <li
            key={ligne.id}
            className="flex min-h-16 flex-wrap items-center justify-between gap-x-4 gap-y-1.5 border-b border-separateur py-2 last:border-b-0"
          >
            {/* 128 px : nom et segments tiennent côte à côte dès 360 px. */}
            <div className="flex min-w-0 flex-1 basis-32 flex-col">
              <span className="text-small font-medium text-texte-1">
                {ligne.nom}
              </span>
              {ligne.detail ? (
                <span className="text-caption text-texte-2">
                  {ligne.detail}
                </span>
              ) : null}
            </div>
            <ChoixSegmente
              libelle={`Présence de ${ligne.nom}`}
              segments={options}
              valeur={ligne.valeur}
              desactive={lectureSeule}
              surChangement={(valeur) => surChoix(ligne.id, valeur)}
              onKeyDown={(evenement) => clavier(evenement, ligne)}
            />
            {/* Sous toute la ligne : les segments ne bougent pas sous le doigt. */}
            {ligne.complement || ligne.erreur ? (
              <div className="flex basis-full flex-col gap-1">
                {ligne.complement}
                {ligne.erreur ? (
                  <span role="alert" className="text-caption text-danger">
                    {ligne.erreur}
                  </span>
                ) : null}
              </div>
            ) : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
