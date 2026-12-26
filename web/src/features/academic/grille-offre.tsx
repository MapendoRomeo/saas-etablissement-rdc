"use client";

/**
 * Grille des coefficients et des heures, au clavier : Entrée ou ↓ passe à la
 * matière suivante, Maj+Entrée ou ↑ à la précédente, Tab à la colonne voisine.
 * Coller une colonne copiée d'un tableur remplit les lignes suivantes.
 */

import * as React from "react";
import { erreurCoefficient, erreurHeures } from "@/features/academic/schemas";
import { cn } from "@/lib/utils";

export type LigneGrille = {
  id: string;
  nom: string;
  detail: string;
  coefficient: string;
  heures: string;
  /** Valeurs du tronc commun, affichées en gris dans une case vide. */
  inviteCoefficient?: string;
  inviteHeures?: string;
  etat: string | null;
  change: boolean;
};

type Colonne = "coefficient" | "heures";
type Valeur = Pick<LigneGrille, Colonne>;

export function erreursLigne(ligne: Valeur): string[] {
  const { coefficient, heures } = ligne;
  if (coefficient.trim() === "") {
    return heures.trim() === "" ? [] : ["Indiquez aussi le coefficient."];
  }
  return [
    erreurCoefficient(coefficient),
    heures.trim() === "" ? null : erreurHeures(heures),
  ].filter((message): message is string => message !== null);
}

const COLONNES: readonly { cle: Colonne; titre: string; annonce: string }[] = [
  { cle: "coefficient", titre: "Coefficient", annonce: "Coefficient" },
  { cle: "heures", titre: "Heures / sem.", annonce: "Heures par semaine" },
];

export function GrilleOffre({
  legende,
  lignes,
  lectureSeule,
  surSaisie,
}: {
  legende: string;
  lignes: readonly LigneGrille[];
  lectureSeule: boolean;
  surSaisie: (id: string, valeur: Valeur) => void;
}) {
  const prefixe = React.useId();
  const grille = React.useRef<HTMLTableElement>(null);

  function clavier(
    evenement: React.KeyboardEvent<HTMLInputElement>,
    index: number,
    colonne: Colonne,
  ) {
    const { key, shiftKey } = evenement;
    const pas =
      key === "ArrowDown" || (key === "Enter" && !shiftKey)
        ? 1
        : key === "ArrowUp" || (key === "Enter" && shiftKey)
          ? -1
          : 0;
    if (pas === 0) return;
    evenement.preventDefault();
    const cible = grille.current?.querySelector<HTMLInputElement>(
      `[data-cellule="${colonne}-${index + pas}"]`,
    );
    cible?.focus();
    cible?.select();
  }

  function coller(
    evenement: React.ClipboardEvent<HTMLInputElement>,
    index: number,
    colonne: Colonne,
  ) {
    const rangees = evenement.clipboardData
      .getData("text")
      .replace(/\r?\n$/, "")
      .split(/\r?\n/)
      .map((texte) => texte.split("\t").map((valeur) => valeur.trim()));
    if (rangees.length < 2 && (rangees[0]?.length ?? 0) < 2) return;
    evenement.preventDefault();
    rangees.forEach((valeurs, rang) => {
      const ligne = lignes[index + rang];
      if (!ligne) return;
      surSaisie(
        ligne.id,
        colonne === "heures"
          ? { coefficient: ligne.coefficient, heures: valeurs[0]! }
          : {
              coefficient: valeurs[0]!,
              heures: valeurs[1] ?? ligne.heures,
            },
      );
    });
  }

  const entete =
    "sticky top-13 z-10 h-9 border-b border-separateur bg-fond text-micro font-semibold text-texte-2";
  return (
    <table
      ref={grille}
      className="w-full max-w-3xl border-collapse text-small"
    >
      <caption className="sr-only">
        {legende}. Entrée passe à la matière suivante, Maj et Entrée à la
        précédente.
      </caption>
      <thead>
        <tr>
          <th scope="col" className={cn(entete, "pr-4 text-left")}>
            Matière
          </th>
          {COLONNES.map(({ cle, titre }) => (
            <th
              key={cle}
              scope="col"
              className={cn(entete, "w-24 pl-3 text-right md:w-30")}
            >
              {titre}
            </th>
          ))}
          <th
            scope="col"
            className={cn(entete, "hidden w-32 pl-4 text-left md:table-cell")}
          >
            État
          </th>
        </tr>
      </thead>
      <tbody>
        {lignes.map((ligne, index) => {
          const erreurs = erreursLigne(ligne);
          const idErreur = `${prefixe}${ligne.id}`;
          return (
            <tr
              key={ligne.id}
              className="border-b border-separateur last:border-b-0"
            >
              <th scope="row" className="py-1.5 pr-4 text-left font-normal">
                <span className="font-medium text-texte-1">{ligne.nom}</span>{" "}
                <span className="font-mono text-caption text-texte-3">
                  {ligne.detail}
                </span>
                {erreurs.length > 0 ? (
                  <span
                    id={idErreur}
                    role="alert"
                    className="block text-caption text-danger"
                  >
                    {erreurs.join(" ")}
                  </span>
                ) : null}
                {/* Au téléphone, l'état n'a pas de colonne : il suit le nom. */}
                <span className="block text-caption text-texte-2 md:hidden">
                  {ligne.etat}
                </span>
              </th>
              {COLONNES.map(({ cle, annonce }) => {
                const invite =
                  cle === "coefficient"
                    ? ligne.inviteCoefficient
                    : ligne.inviteHeures;
                return (
                  <td key={cle} className="py-1.5 pl-3 text-right">
                    <input
                      data-cellule={`${cle}-${index}`}
                      type="text"
                      inputMode="decimal"
                      autoComplete="off"
                      aria-label={`${annonce} de ${ligne.nom}${
                        invite ? `, tronc commun ${invite}` : ""
                      }`}
                      aria-invalid={erreurs.length > 0 ? true : undefined}
                      aria-describedby={
                        erreurs.length > 0 ? idErreur : undefined
                      }
                      placeholder={invite}
                      value={ligne[cle]}
                      disabled={lectureSeule}
                      onChange={(evenement) =>
                        surSaisie(ligne.id, {
                          coefficient: ligne.coefficient,
                          heures: ligne.heures,
                          [cle]: evenement.target.value,
                        })
                      }
                      onKeyDown={(evenement) => clavier(evenement, index, cle)}
                      onPaste={(evenement) => coller(evenement, index, cle)}
                      onFocus={(evenement) => evenement.target.select()}
                      className="h-11 w-20 rounded-sm border border-bordure-champ bg-fond px-2 text-right text-body tabular placeholder:text-texte-3 focus-visible:border-action focus-visible:outline-2 focus-visible:-outline-offset-1 disabled:border-separateur disabled:bg-structure disabled:text-texte-2 aria-invalid:border-danger md:h-8 md:w-24 md:text-small pointer-coarse:h-11"
                    />
                  </td>
                );
              })}
              <td className="hidden pl-4 text-texte-2 md:table-cell">
                {ligne.etat}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
