import type { Metadata } from "next";
import { EcranMatieres } from "@/features/academic/matieres";

/* Matières et offres par grade (US-06-07, US-06-08). */

export const metadata: Metadata = {
  title: "Matières",
  description:
    "Définissez les matières de l'école, leurs coefficients et leurs heures par grade.",
};

export default function MatieresPage() {
  return <EcranMatieres />;
}
