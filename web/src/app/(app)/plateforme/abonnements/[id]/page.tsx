import type { Metadata } from "next";
import { Suspense } from "react";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheAbonnement } from "@/features/abonnements/fiche-abonnement";

export const metadata: Metadata = { title: "Abonnement" };

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheAbonnement id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense fallback={<SkeletonTable />}>
      <Contenu params={params} />
    </Suspense>
  );
}
