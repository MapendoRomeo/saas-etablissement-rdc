import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { EcranEvaluation } from "@/features/assessment/evaluation";

/* Notes d'une évaluation : saisie, publication et corrections
 * (US-11-03, US-11-04, UX-GRD-02). */

export const metadata: Metadata = {
  title: "Notes",
  description: "Saisissez, publiez ou corrigez les notes d'une évaluation.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <EcranEvaluation id={id} />;
}

export default function EvaluationPage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage>
          <SkeletonTable rows={10} columns={3} />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
