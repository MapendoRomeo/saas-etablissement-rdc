"use client";

/**
 * Onglets de la fiche élève. Un autre module (présences, notes, finances,
 * documents…) ajoute le sien par une seule entrée ici : la fiche filtre selon
 * la permission et transmet l'élève.
 */

import type { ReactNode } from "react";
import { OngletAssiduite } from "@/features/attendance/assiduite";
import { EmisPourUnEleve } from "@/features/documents/documents-emis";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { DossierEleve } from "@/features/eleves/dossier-eleve";
import { OngletSante } from "@/features/eleves/sante";
import type { Eleve } from "@/features/eleves/types";

export type OngletFicheEleve = {
  cle: string;
  libelle: string;
  /** Permission exigée ; absente : visible avec la fiche. */
  permission?: string;
  /** Module d'abonnement sans lequel l'API refuserait l'onglet. */
  module?: string;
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
    module: "attendance",
    rendu: (eleve) => <OngletAssiduite id={eleve.id} />,
  },
  {
    cle: "documents",
    libelle: "Documents",
    permission: "document.read",
    module: "documents",
    rendu: (eleve) => (
      <div className="flex flex-col gap-8">
        <DocumentsLies
          type="student"
          id={eleve.id}
          libelle={eleve.display_name}
        />
        <EmisPourUnEleve id={eleve.id} />
      </div>
    ),
  },
  {
    cle: "sante",
    libelle: "Santé",
    permission: "student.medical.read",
    rendu: (eleve) => <OngletSante eleve={eleve} />,
  },
];
