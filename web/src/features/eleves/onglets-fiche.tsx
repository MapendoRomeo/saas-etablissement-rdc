"use client";

/**
 * Onglets de la fiche élève. Un autre module (présences, notes, finances,
 * documents…) ajoute le sien par une seule entrée ici : la fiche filtre selon
 * la permission et transmet l'élève.
 */

import type { ReactNode } from "react";
import { OngletAssiduite } from "@/features/attendance/assiduite";
import { DossierEleve } from "@/features/eleves/dossier-eleve";
import { OngletSante } from "@/features/eleves/sante";
import type { Eleve } from "@/features/eleves/types";

export type OngletFicheEleve = {
  cle: string;
  libelle: string;
  /** Permission exigée ; absente : visible avec la fiche. */
  permission?: string;
  rendu: (eleve: Eleve) => ReactNode;
};

export const ONGLETS_FICHE_ELEVE: readonly OngletFicheEleve[] = [
  {
    cle: "dossier",
    libelle: "Dossier",
    rendu: (eleve) => <DossierEleve eleve={eleve} />,
  },
  {
    cle: "presences",
    libelle: "Présences",
    permission: "attendance.read",
    rendu: (eleve) => <OngletAssiduite id={eleve.id} />,
  },
  {
    cle: "sante",
    libelle: "Santé",
    permission: "student.medical.read",
    rendu: (eleve) => <OngletSante eleve={eleve} />,
  },
];
