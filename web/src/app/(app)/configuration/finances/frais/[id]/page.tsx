import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { ModifierFrais } from "@/features/finance/formulaire-frais";

export const metadata: Metadata = {
  title: "Modifier un frais",
  description: "Montant, élèves concernés et échéances d'un frais scolaire.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <ModifierFrais id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Modifier le frais" />
      <Suspense>
        <Contenu params={params} />
      </Suspense>
    </CorpsPage>
  );
}
