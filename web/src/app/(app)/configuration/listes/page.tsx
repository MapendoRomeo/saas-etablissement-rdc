import type { Metadata } from "next";
import { EcranListes } from "@/features/tenant/listes-ecole";

/* Catégories d'élèves (FR-FIN-001) et types de contrat (FR-TNT-009). */

export const metadata: Metadata = {
  title: "Catégories et contrats",
  description:
    "Les catégories d'élèves et les types de contrat de votre établissement.",
};

export default function ListesPage() {
  return <EcranListes />;
}
