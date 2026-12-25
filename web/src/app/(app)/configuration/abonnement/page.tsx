import type { Metadata } from "next";
import { AbonnementEtablissement } from "@/features/abonnements/abonnement-etablissement";

export const metadata: Metadata = {
  title: "Abonnement",
  description: "Offre, factures et accès du support de votre établissement.",
};

export default function Page() {
  return <AbonnementEtablissement />;
}
