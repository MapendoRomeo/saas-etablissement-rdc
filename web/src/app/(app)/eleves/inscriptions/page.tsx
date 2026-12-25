import type { Metadata } from "next";
import { ListeInscriptions } from "@/features/eleves/liste-inscriptions";

/* Inscriptions de l'année (US-07-02, US-07-05, UX-STD-04, UX-STD-05). */

export const metadata: Metadata = {
  title: "Inscriptions",
  description: "Suivez les inscriptions de l'année et les changements de classe.",
};

export default function InscriptionsPage() {
  return <ListeInscriptions />;
}
