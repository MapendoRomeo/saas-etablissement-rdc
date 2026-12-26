import type { Metadata } from "next";
import { EcranCarnet } from "@/features/assessment/carnet";

/* Carnet d'un cours : élèves en lignes, évaluations en colonnes (UX-ASM-04). */

export const metadata: Metadata = {
  title: "Carnet du cours",
  description:
    "Toutes les notes d'un cours pour une période, avec la moyenne de chaque élève.",
};

export default function CarnetPage() {
  return <EcranCarnet />;
}
