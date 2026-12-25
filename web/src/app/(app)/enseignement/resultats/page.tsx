import type { Metadata } from "next";
import { EcranResultats } from "@/features/assessment/resultats";

/* Résultats d'une classe et statistiques (US-11-05, US-11-06, UX-GRD-03). */

export const metadata: Metadata = {
  title: "Résultats",
  description:
    "Consultez les résultats d'une classe par cours, les places et les notes manquantes.",
};

export default function ResultatsPage() {
  return <EcranResultats />;
}
