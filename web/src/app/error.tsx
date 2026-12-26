"use client";

import { CadreFeuille } from "@/features/auth/cadre";
import { DessinMineCassee } from "@/features/auth/dessins";
import { EtatErreur } from "@/features/auth/etat-erreur";

export default function Erreur({
  error,
  retry,
}: {
  error: unknown;
  retry: () => void;
}) {
  return (
    <CadreFeuille
      dessin={<DessinMineCassee className="absolute inset-0 size-full" />}
    >
      <EtatErreur erreur={error} surNouvelEssai={retry} />
    </CadreFeuille>
  );
}
