import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FeuilleAppel } from "@/features/attendance/feuille-appel";

/* Feuille d'appel : saisie, validation, correction (US-10-01, US-10-02). */

export const metadata: Metadata = {
  title: "Feuille d'appel",
  description: "Notez les présences d'une classe, puis validez l'appel.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FeuilleAppel id={id} />;
}

export default function FeuilleAppelPage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage>
          <SkeletonTable
            rows={10}
            columns={2}
            label="Chargement de la feuille d'appel…"
          />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
