import type { Metadata } from "next";
import { EcranRapports } from "@/features/reporting/rapports";

/* Bibliothèque de rapports (US-17-02 à US-17-05, UX-RPT-01 à 03). */

export const metadata: Metadata = {
  title: "Rapports",
  description:
    "Effectifs, assiduité, résultats, finances, personnel et paie de l'année, avec export.",
};

export default function RapportsPage() {
  return <EcranRapports />;
}
