import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranCalendrier } from "@/features/tenant/annee-edition";

export const metadata: Metadata = {
  title: "Calendrier de l'année",
  description: "Dates de l'année et de ses périodes.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <EcranCalendrier id={id} />;
}

export default function CalendrierPage({ params }: PageProps) {
  return (
    <Suspense fallback={null}>
      <Contenu params={params} />
    </Suspense>
  );
}
