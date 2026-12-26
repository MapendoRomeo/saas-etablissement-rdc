import type { Metadata } from "next";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { NouveauFrais } from "@/features/finance/formulaire-frais";

export const metadata: Metadata = {
  title: "Ajouter un frais",
  description: "Montant, élèves concernés et échéances d'un frais scolaire.",
};

export default function Page() {
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Ajouter un frais" />
      <NouveauFrais />
    </CorpsPage>
  );
}
