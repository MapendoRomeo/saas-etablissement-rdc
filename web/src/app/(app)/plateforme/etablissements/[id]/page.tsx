import type { Metadata } from "next";
import { Suspense } from "react";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheDeLEcole } from "@/features/plateforme/fiche-ecole";

export const metadata: Metadata = { title: "École" };

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheDeLEcole id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense fallback={<SkeletonTable />}>
      <Contenu params={params} />
    </Suspense>
  );
}
