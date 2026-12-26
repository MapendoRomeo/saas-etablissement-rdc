import type { Metadata } from "next";
import { Suspense } from "react";
import { EcranFiche } from "@/features/paie/fiches";

export const metadata: Metadata = {
  title: "Ma fiche de paie",
  description: "Votre fiche de paie, à imprimer ou télécharger.",
};

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return (
    <EcranFiche
      id={id}
      parent={{ href: "/compte/fiches-de-paie", libelle: "Mes fiches de paie" }}
    />
  );
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense>
      <Contenu params={params} />
    </Suspense>
  );
}
