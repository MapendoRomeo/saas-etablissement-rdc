import type { Metadata } from "next";
import { Suspense } from "react";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheDemande } from "@/features/demandes/fiche-demande";

export const metadata: Metadata = { title: "Demande d'inscription" };

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheDemande id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense fallback={<SkeletonTable />}>
      <Contenu params={params} />
    </Suspense>
  );
}
