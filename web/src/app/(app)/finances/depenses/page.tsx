import type { Metadata } from "next";
import { EcranDepenses } from "@/features/cash/depenses";

export const metadata: Metadata = {
  title: "Dépenses",
  description: "Dépenses de l'établissement, de la saisie au paiement.",
};

export default function Page() {
  return <EcranDepenses />;
}
