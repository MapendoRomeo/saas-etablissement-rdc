import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranCycle } from "@/features/paie/cycle";

export const metadata: Metadata = {
  title: "Cycle de paie",
  description: "Vérifier, approuver et verser un cycle de paie.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <EcranCycle id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense>
      <Contenu params={params} />
    </Suspense>
  );
}
