import type { Metadata } from "next";
import { ImporterDesEleves } from "@/features/eleves/import-depot";

/* Importer ses élèves : déposer un fichier (US-07-07, UX-STD-08). */

export const metadata: Metadata = {
  title: "Importer des élèves",
  description: "Déposez la liste de vos élèves au lieu de les saisir un par un.",
};

export default function ImportElevesPage() {
  return <ImporterDesEleves />;
}
