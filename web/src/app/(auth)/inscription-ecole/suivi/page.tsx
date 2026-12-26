import type { Metadata } from "next";
import { Suspense } from "react";
import { EnteteEtape } from "@/features/auth/cadre";
import { EnCours } from "@/features/auth/en-cours";
import {
  extraireJetonInvitation,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";
import { SuiviDemandeInscription } from "@/features/demandes/suivi-demande";

/* Suivre une demande d'inscription (UX-PLT-02), par le lien reçu par e-mail. */

export const metadata: Metadata = {
  title: "Suivre ma demande",
  description: "Où en est la demande d'inscription de votre école.",
};

type Proprietes = { searchParams: Promise<ParametresRecherche> };

async function Contenu({ searchParams }: Proprietes) {
  // `?token=…`, comme les autres liens envoyés par e-mail.
  return (
    <SuiviDemandeInscription token={extraireJetonInvitation(await searchParams)} />
  );
}

export default function SuiviDemandePage({ searchParams }: Proprietes) {
  return (
    <Suspense
      fallback={
        <div className="flex flex-col gap-8">
          <EnteteEtape titre="Suivre ma demande" />
          <EnCours>Chargement en cours…</EnCours>
        </div>
      }
    >
      <Contenu searchParams={searchParams} />
    </Suspense>
  );
}
