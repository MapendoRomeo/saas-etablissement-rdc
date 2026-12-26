import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { ApercuImport } from "@/features/eleves/import-apercu";

/* Relire, corriger puis confirmer un import d'élèves (US-07-07, UX-STD-08). */

export const metadata: Metadata = {
  title: "Relire un import d'élèves",
  description: "Corrigez les lignes signalées, puis importez vos élèves.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <ApercuImport id={id} />;
}

export default function RelireImportPage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage>
          <EntetePage titre="Relire l'import" />
          <SkeletonTable />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
