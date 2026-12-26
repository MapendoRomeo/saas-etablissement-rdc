import type { Metadata } from "next";
import { EcranVueEnsemble } from "@/features/plateforme/vue-ensemble";

export const metadata: Metadata = {
  title: "Tableau de bord de la plateforme",
  description: "Écoles, abonnements, échéances et impayés.",
};

export default function Page() {
  return <EcranVueEnsemble />;
}
