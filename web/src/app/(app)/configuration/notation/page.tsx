import type { Metadata } from "next";
import { EcranNotation } from "@/features/assessment/notation";

/* Paramètres de notation (US-11-01, UX-TNT-07). */

export const metadata: Metadata = {
  title: "Notation",
  description:
    "Définissez les catégories d'évaluation, les barèmes, les appréciations et la règle de décision.",
};

export default function NotationPage() {
  return <EcranNotation />;
}
