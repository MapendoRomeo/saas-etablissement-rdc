import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { DossierEnfant } from "@/features/famille/dossier-enfant";
import { SqueletteLignes } from "@/features/famille/ligne";

/* Dossier scolaire d'un enfant (UX-PAR-02 à 06). La rubrique ouverte est dans
 * l'URL (`?onglet=`) : les notifications y mènent directement. */

export const metadata: Metadata = {
  title: "Dossier de l'élève",
  description:
    "Notes, bulletins, absences, emploi du temps et paiements d'un enfant.",
};

type PageProps = { params: Promise<{ eleveId: string }> };

const IDENTIFIANT = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

async function Contenu({ params }: PageProps) {
  const { eleveId } = await params;
  // Lien incomplet (ancienne notification sans élève) : l'accueil y répond.
  if (!IDENTIFIANT.test(eleveId)) redirect("/famille");
  // Un autre enfant repart d'un écran neuf : rien du précédent ne subsiste.
  return <DossierEnfant key={eleveId} eleveId={eleveId} />;
}

export default function EnfantPage({ params }: PageProps) {
  return (
    <Suspense
      fallback={
        <CorpsPage largeur="fiche">
          <SqueletteLignes lignes={6} libelle="Chargement du dossier…" />
        </CorpsPage>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
