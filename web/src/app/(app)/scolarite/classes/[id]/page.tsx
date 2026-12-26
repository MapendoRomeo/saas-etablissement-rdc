import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheClasse } from "@/features/academic/fiche-classe";

/* Fiche d'une classe : cours, élèves, titulaire (US-06-06, UC-ACD-007). */

export const metadata: Metadata = {
  title: "Classe",
  description: "Consultez les cours et les élèves d'une classe.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheClasse id={id} />;
}

export default function ClassePage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage>
          <SkeletonTable label="Chargement de la classe…" />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
