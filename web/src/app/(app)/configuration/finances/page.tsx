import type { Metadata } from "next";
import { EcranConfigurationFinances } from "@/features/finance/configuration";

export const metadata: Metadata = {
  title: "Frais scolaires",
  description:
    "Grille des frais, échéanciers, catégories d'élèves, modes de paiement et caisses.",
};

export default function Page() {
  return <EcranConfigurationFinances />;
}
