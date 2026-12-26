import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { AssiduiteEleve } from "@/features/attendance/assiduite";

/* Assiduité d'un élève (US-10-03). */

export const metadata: Metadata = {
  title: "Assiduité de l'élève",
  description: "Consultez les absences, les retards et le taux d'assiduité.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <AssiduiteEleve id={id} />;
}

export default function AssiduiteElevePage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage>
          <SkeletonTable
            rows={8}
            columns={4}
            label="Chargement de l'assiduité…"
          />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
