"use client";

import { DessinMineCassee } from "@/features/auth/dessins";
import { EtatErreur } from "@/features/auth/etat-erreur";

/* Dans la coque : la navigation reste utilisable quand un écran échoue. */
export default function ErreurEcran({
  error,
  retry,
}: {
  error: unknown;
  retry: () => void;
}) {
  return (
    <div className="flex min-h-[70dvh] flex-col justify-center gap-10 px-4 py-10 md:px-6 lg:flex-row-reverse lg:items-center lg:justify-end lg:gap-14 xl:px-8">
      <div className="relative h-52 w-full max-w-100 shrink-0 overflow-hidden rounded-xl bg-toile lg:h-100">
        <DessinMineCassee className="absolute inset-0 size-full" />
      </div>
      <div className="max-w-100">
        <EtatErreur erreur={error} surNouvelEssai={retry} />
      </div>
    </div>
  );
}
