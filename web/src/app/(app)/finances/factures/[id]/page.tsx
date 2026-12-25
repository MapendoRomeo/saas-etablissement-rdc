import type { Metadata } from "next";
import { Suspense } from "react";
import { FicheFacture } from "@/features/finance/fiche-facture";

export const metadata: Metadata = {
  title: "Facture",
  description: "Lignes, échéances et encaissements d'une facture.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheFacture id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense>
      <Contenu params={params} />
    </Suspense>
  );
}
