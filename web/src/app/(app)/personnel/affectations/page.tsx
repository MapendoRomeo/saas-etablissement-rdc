import type { Metadata } from "next";
import { EcranAffectations } from "@/features/personnel/ecran-affectations";

export const metadata: Metadata = {
  title: "Affectations",
  description: "Titulaire et enseignant de chaque cours, classe par classe.",
};

export default function AffectationsPage() {
  return <EcranAffectations />;
}
