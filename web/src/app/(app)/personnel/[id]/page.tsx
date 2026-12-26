import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranFicheEmploye } from "@/features/personnel/ecran-fiche";

export const metadata: Metadata = {
  title: "Fiche employé",
  description: "Identité, contrats, affectations et compte d'un employé.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Fiche({ params }: PageProps) {
  const { id } = await params;
  return <EcranFicheEmploye id={id} />;
}

export default function FicheEmployePage({ params }: PageProps) {
  return (
    <Suspense>
      <Fiche params={params} />
    </Suspense>
  );
}
