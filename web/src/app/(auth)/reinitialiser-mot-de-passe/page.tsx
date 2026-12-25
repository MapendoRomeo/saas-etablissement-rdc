import type { Metadata } from "next";
import { Suspense } from "react";
import { EnteteEtape } from "@/features/auth/cadre";
import { ReinitialisationMotDePasse } from "@/features/auth/reinitialisation-mot-de-passe";
import {
  extraireJetonReinitialisation,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";

export const metadata: Metadata = {
  title: "Réinitialiser votre mot de passe",
  description:
    "Définissez un nouveau mot de passe pour retrouver l'accès à votre compte.",
};

async function ContenuReinitialisation({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  const token = extraireJetonReinitialisation(await searchParams);
  return <ReinitialisationMotDePasse token={token} />;
}

export default function ReinitialiserMotDePassePage({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  return (
    <Suspense
      fallback={
        <div className="flex flex-col gap-8">
          <EnteteEtape titre="Réinitialiser votre mot de passe" />
          <p role="status" className="text-small text-texte-2">
            Chargement en cours…
          </p>
        </div>
      }
    >
      <ContenuReinitialisation searchParams={searchParams} />
    </Suspense>
  );
}
