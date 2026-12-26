import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranRecu } from "@/features/cash/recu";

export const metadata: Metadata = {
  title: "Reçu",
  description: "Reçu de paiement à télécharger ou à imprimer.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <EcranRecu id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense>
      <Contenu params={params} />
    </Suspense>
  );
}
