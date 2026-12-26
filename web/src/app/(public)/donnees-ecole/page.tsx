import type { Metadata } from "next";
import { Suspense } from "react";
import { EnCours } from "@/features/auth/en-cours";
import { EcoleFermeeEcran } from "@/features/donnees-ecole/ecole-fermee";

/* École suspendue ou archivée : son propriétaire reprend ses données (FR-SAAS-005). */

export const metadata: Metadata = {
  title: "Reprendre les données de l'école",
  description:
    "Le propriétaire d'une école suspendue ou archivée en reprend les données.",
  robots: { index: false, follow: false, nocache: true },
};

export default function Page() {
  return (
    <Suspense fallback={<EnCours>Ouverture…</EnCours>}>
      <EcoleFermeeEcran />
    </Suspense>
  );
}
