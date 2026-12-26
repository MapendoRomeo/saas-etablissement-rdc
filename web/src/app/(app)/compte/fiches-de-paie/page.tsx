import type { Metadata } from "next";
import { EcranMesFiches } from "@/features/paie/fiches";

export const metadata: Metadata = {
  title: "Mes fiches de paie",
  description: "Vos fiches de paie, à consulter ou télécharger.",
};

export default function Page() {
  return <EcranMesFiches />;
}
