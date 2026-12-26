import type { Metadata } from "next";
import { EcranFactures } from "@/features/abonnements/factures";

export const metadata: Metadata = {
  title: "Facturation",
  description: "Factures d'abonnement, règlements et taux de change.",
};

export default function Page() {
  return <EcranFactures />;
}
