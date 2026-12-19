import type { Metadata } from "next";
import { Suspense } from "react";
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
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Réinitialisation
          </p>
          <h1 className="text-heading font-semibold">
            Réinitialiser votre mot de passe
          </h1>
          <p className="text-body text-neutral-700">
            Choisissez un nouveau mot de passe pour retrouver l&apos;accès à
            votre espace.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <Suspense
            fallback={
              <p className="text-small text-neutral-700">
                Chargement en cours…
              </p>
            }
          >
            <ContenuReinitialisation searchParams={searchParams} />
          </Suspense>
        </section>
      </div>
    </main>
  );
}
