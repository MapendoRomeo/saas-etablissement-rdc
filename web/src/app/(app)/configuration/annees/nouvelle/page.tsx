import type { Metadata } from "next";
import { EcranNouvelleAnnee } from "@/features/tenant/annee-edition";

export const metadata: Metadata = {
  title: "Préparer une année scolaire",
  description: "Dates de l'année et découpage en périodes.",
};

export default function NouvelleAnneePage() {
  return <EcranNouvelleAnnee />;
}
