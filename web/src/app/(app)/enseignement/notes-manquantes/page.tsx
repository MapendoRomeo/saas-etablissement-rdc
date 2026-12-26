import type { Metadata } from "next";
import { EcranNotesManquantes } from "@/features/assessment/notes-manquantes";

/* Évaluations incomplètes et relance des enseignants (UX-ASM-07). */

export const metadata: Metadata = {
  title: "Notes manquantes",
  description:
    "Les évaluations où il manque des notes, et l'enseignant à prévenir.",
};

export default function NotesManquantesPage() {
  return <EcranNotesManquantes />;
}
