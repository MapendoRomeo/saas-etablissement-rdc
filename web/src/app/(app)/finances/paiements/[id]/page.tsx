import type { Metadata } from "next";
import { Suspense } from "react";
import { FichePaiement } from "@/features/cash/fiche-paiement";

export const metadata: Metadata = {
  title: "Paiement",
  description: "Factures réglées, reçu et remboursements d'un paiement.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FichePaiement id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense>
      <Contenu params={params} />
    </Suspense>
  );
}
