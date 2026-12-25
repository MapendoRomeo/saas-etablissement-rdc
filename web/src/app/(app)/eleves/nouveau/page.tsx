import type { Metadata } from "next";
import { NouvelEleve } from "@/features/eleves/nouvel-eleve";

/* Inscription d'un nouvel élève (US-07-01, US-07-02, UX-STD-03, UX-STD-04). */

export const metadata: Metadata = {
  title: "Inscrire un élève",
  description: "Enregistrez un élève, ses tuteurs et sa classe.",
};

export default function NouvelElevePage() {
  return <NouvelEleve />;
}
