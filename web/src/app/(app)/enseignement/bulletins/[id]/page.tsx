import type { Metadata } from "next";
import { Suspense } from "react";
import { FicheBulletin } from "@/features/reportcard/fiche-bulletin";

export const metadata: Metadata = {
  title: "Bulletin",
  description: "Aperçu, document et versions d'un bulletin.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <FicheBulletin id={id} />;
}

export default function BulletinPage({ params }: PageProps) {
  return (
    <Suspense fallback={null}>
      <Contenu params={params} />
    </Suspense>
  );
}
