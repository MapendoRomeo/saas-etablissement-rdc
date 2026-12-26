import type { Metadata } from "next";
import { Suspense } from "react";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheFacture } from "@/features/abonnements/fiche-facture";

export const metadata: Metadata = { title: "Facture" };

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheFacture id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense fallback={<SkeletonTable />}>
      <Contenu params={params} />
    </Suspense>
  );
}
