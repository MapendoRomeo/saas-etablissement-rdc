"use client";

/**
 * Appel d'une classe : trois réponses par élève, qui changent sans mouvement.
 * Au clavier, une lettre note l'élève et passe au suivant ; ↑ et ↓ changent
 * d'élève. Une absence justifiée est une absence, précisée sous le nom.
 */

import * as React from "react";
import {
  ChoixSegmente,
  type SegmentChoix,
} from "@/components/patterns/choix-segmente";
import type { StatutPresence } from "@/features/attendance/types";
import { PhotoEleve } from "@/features/eleves/photo-eleve";

const SEGMENTS: readonly SegmentChoix[] = [
  { valeur: "present", libelle: "Présent", court: "P", ton: "success" },
  { valeur: "absent", libelle: "Absent", court: "A", ton: "danger" },
  { valeur: "late", libelle: "Retard", court: "R", ton: "warning" },
];

const TOUCHES: Readonly<Record<string, StatutPresence>> = {
  p: "present",
  a: "absent",
  r: "late",
  j: "absent_justified",
};

export type LigneAppel = {
  id: string;
  eleve: string;
  nom: string;
  /** Version de sa photo ; sans elle, ses initiales. */
  photo?: string;
  detail: string;
  /** `null` tant que rien n'est choisi : jamais « présent » par défaut. */
  statut: StatutPresence | null;
  erreur?: string;
  /** Minutes, motif, remarque : sous la ligne d'un élève signalé. */
  complement?: React.ReactNode;
};

/** Donne le focus à l'élève voisin, sur sa réponse ou sur la première. */
function allerEleve(groupe: HTMLElement, pas: number) {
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

export function GrilleAppel({
  legende,
  lignes,
  surChoix,
}: {
  /** Décrit la liste, ex. « Appel de 1re Électronique A ». */
  legende: string;
  lignes: readonly LigneAppel[];
  surChoix: (id: string, statut: StatutPresence) => void;
}) {
  function clavier(
    evenement: React.KeyboardEvent<HTMLDivElement>,
    ligne: LigneAppel,
  ) {
    if (evenement.ctrlKey || evenement.metaKey || evenement.altKey) return;
    const { key, currentTarget } = evenement;
    if (key === "ArrowDown" || key === "ArrowUp") {
      evenement.preventDefault();
      allerEleve(currentTarget, key === "ArrowDown" ? 1 : -1);
      return;
    }
    const statut = TOUCHES[key.toLowerCase()];
    if (statut) {
      evenement.preventDefault();
      surChoix(ligne.id, statut);
      allerEleve(currentTarget, 1);
    }
  }

  return (
    <div data-grille="presences">
      <p className="pb-1 text-caption text-texte-2 md:hidden">
        P : présent · A : absent · R : retard
      </p>
      <ul aria-label={legende} className="flex max-w-4xl flex-col">
        {lignes.map((ligne) => (
          <li
            key={ligne.id}
            className="flex min-h-16 flex-wrap items-center gap-x-3 gap-y-2 border-b border-separateur py-2.5 last:border-b-0"
          >
            <PhotoEleve id={ligne.eleve} nom={ligne.nom} version={ligne.photo} />
            {/* 96 px : nom et réponses tiennent côte à côte dès 360 px. */}
            <div className="flex min-w-0 flex-1 basis-24 flex-col">
              <span className="text-small font-semibold break-words text-texte-1 md:text-body">
                {ligne.nom}
              </span>
              <span className="text-caption text-texte-2 tabular">
                {ligne.detail}
              </span>
            </div>
            <ChoixSegmente
              libelle={`Présence de ${ligne.nom}`}
              segments={SEGMENTS}
              valeur={
                ligne.statut === "absent_justified" ? "absent" : ligne.statut
              }
              surChangement={(valeur) =>
                surChoix(ligne.id, valeur as StatutPresence)
              }
              onKeyDown={(evenement) => clavier(evenement, ligne)}
            />
            {/* Sous toute la ligne : les réponses ne bougent pas sous le doigt. */}
            {ligne.complement || ligne.erreur ? (
              <div className="flex basis-full flex-col gap-1 md:pl-12">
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
