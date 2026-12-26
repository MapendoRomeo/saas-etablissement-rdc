import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranFicheEnseignant } from "@/features/personnel/ecran-enseignant";

export const metadata: Metadata = {
  title: "Fiche enseignant",
  description: "Cours, classes et charge horaire d'un enseignant.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Fiche({ params }: PageProps) {
  const { id } = await params;
  return <EcranFicheEnseignant id={id} />;
}

export default function FicheEnseignantPage({ params }: PageProps) {
  return (
    <Suspense>
      <Fiche params={params} />
    </Suspense>
  );
}
