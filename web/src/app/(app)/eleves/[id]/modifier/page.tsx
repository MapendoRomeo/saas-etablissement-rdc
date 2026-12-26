import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { ModifierEleve } from "@/features/eleves/modifier-eleve";

/* Correction d'une fiche élève (US-07-06, UX-STD-03). */

export const metadata: Metadata = {
  title: "Modifier un élève",
  description: "Corrigez l'identité et le dossier d'un élève.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <ModifierEleve id={id} />;
}

export default function ModifierElevePage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage largeur="formulaire">
          <EntetePage titre="Modifier l'élève" />
          <SkeletonTable />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
