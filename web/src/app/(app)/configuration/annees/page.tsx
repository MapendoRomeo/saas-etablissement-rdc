import type { Metadata } from "next";
import { EcranAnnees } from "@/features/tenant/annees";

export const metadata: Metadata = {
  title: "Années scolaires",
  description: "Calendrier, périodes, activation et clôture des années.",
};

export default function AnneesPage() {
  return <EcranAnnees />;
}
