import type { Metadata } from "next";
import { AccueilFamille } from "@/features/famille/accueil-famille";

/* Accueil des parents et des élèves (UX-PAR-01). */

export const metadata: Metadata = {
  title: "Mes enfants",
  description:
    "Notes, bulletins, absences, emploi du temps et paiements de vos enfants.",
};

export default function FamillePage() {
  return <AccueilFamille />;
}
