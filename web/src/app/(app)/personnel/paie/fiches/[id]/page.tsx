import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranFiche } from "@/features/paie/fiches";

export const metadata: Metadata = {
  title: "Fiche de paie",
  description: "Fiche de paie d'un employé, à imprimer ou télécharger.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <EcranFiche id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense>
      <Contenu params={params} />
    </Suspense>
  );
}
