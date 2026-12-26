import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheEleve } from "@/features/eleves/fiche-eleve";

/* Fiche d'un élève (US-07-03 à US-07-06, US-18-04, UX-STD-02). */

export const metadata: Metadata = {
  title: "Fiche élève",
  description: "Identité, inscriptions, tuteurs et santé d'un élève.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheEleve id={id} />;
}

export default function FicheElevePage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage largeur="fiche">
          <EntetePage titre="Élève" />
          <SkeletonTable />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
