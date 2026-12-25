import type { Metadata } from "next";
import { ListeEleves } from "@/features/eleves/liste-eleves";

/* Liste des élèves (US-07-04, UX-STD-01). */

export const metadata: Metadata = {
  title: "Élèves",
  description: "Recherchez un élève par nom, matricule ou classe.",
};

export default function ElevesPage() {
  return <ListeEleves />;
}
