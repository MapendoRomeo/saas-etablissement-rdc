import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { OperationEnLot } from "@/features/eleves/operation-en-lot";

/* Réinscription et changement de classe en lot (US-07-02, US-07-05). */

export const metadata: Metadata = {
  title: "Inscriptions en lot",
  description: "Réinscrivez une classe ou changez plusieurs élèves de classe.",
};

type PageProps = {
  searchParams: Promise<{ operation?: string | string[] }>;
};

async function Contenu({ searchParams }: PageProps) {
  const { operation } = await searchParams;
  const choisie = operation === "changement" ? operation : "reinscription";
  return <OperationEnLot key={choisie} operation={choisie} />;
}

export default function InscriptionsEnLotPage({ searchParams }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage largeur="formulaire">
          <EntetePage titre="Inscriptions en lot" />
        </CorpsPage>
      }
    >
      <Contenu searchParams={searchParams} />
    </Suspense>
  );
}
