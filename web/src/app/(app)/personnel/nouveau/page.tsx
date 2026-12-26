import type { Metadata } from "next";
import { EcranCreationEmploye } from "@/features/personnel/ecran-creation";

export const metadata: Metadata = {
  title: "Nouvel employé",
  description: "Enregistrer un membre du personnel, avec ou sans compte.",
};

export default function NouvelEmployePage() {
  return <EcranCreationEmploye />;
}
