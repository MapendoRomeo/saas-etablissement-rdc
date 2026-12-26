import type { Metadata } from "next";
import { Suspense } from "react";
import { EnteteEtape } from "@/features/auth/cadre";
import { EnCours } from "@/features/auth/en-cours";
import { VerificationBulletin } from "@/features/reportcard/verification";

/* Vérifier un bulletin imprimé (UX-RCP-03), depuis son code QR. */

export const metadata: Metadata = {
  title: "Vérifier un bulletin",
  description: "Dites si un bulletin imprimé est authentique.",
  robots: { index: false, follow: false, nocache: true },
};

type Proprietes = { params: Promise<{ code: string }> };

async function Contenu({ params }: Proprietes) {
  return <VerificationBulletin code={(await params).code} />;
}

export default function VerifierPage({ params }: Proprietes) {
  return (
    <Suspense
      fallback={
        <div className="flex flex-col gap-8">
          <EnteteEtape titre="Vérifier un bulletin" />
          <EnCours>Vérification en cours…</EnCours>
        </div>
      }
    >
      <Contenu params={params} />
    </Suspense>
  );
}
