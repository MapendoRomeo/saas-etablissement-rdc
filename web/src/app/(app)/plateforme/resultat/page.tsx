import type { Metadata } from "next";
import { EcranResultat } from "@/features/plateforme/resultat";

export const metadata: Metadata = {
  title: "Dépenses et résultat",
  description: "Ce que la plateforme encaisse et dépense, mois par mois.",
};

export default function Page() {
  return <EcranResultat />;
}
