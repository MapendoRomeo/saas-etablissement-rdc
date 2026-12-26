import type { Metadata } from "next";
import { EcranDemandes } from "@/features/demandes/ecran-demandes";

export const metadata: Metadata = {
  title: "Demandes d'inscription",
  description: "Écoles qui demandent à rejoindre la plateforme.",
};

export default function Page() {
  return <EcranDemandes />;
}
