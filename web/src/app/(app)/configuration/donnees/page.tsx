import type { Metadata } from "next";
import { DonneesDeLEcole } from "@/features/donnees-ecole/page-configuration";

export const metadata: Metadata = {
  title: "Données de l'école",
  description: "Une copie complète des données de votre établissement.",
};

export default function Page() {
  return <DonneesDeLEcole />;
}
