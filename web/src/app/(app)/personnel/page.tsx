import type { Metadata } from "next";
import { EcranPersonnel } from "@/features/personnel/ecran-personnel";

export const metadata: Metadata = {
  title: "Personnel",
  description: "Employés et enseignants de l'établissement.",
};

export default function PersonnelPage() {
  return <EcranPersonnel />;
}
