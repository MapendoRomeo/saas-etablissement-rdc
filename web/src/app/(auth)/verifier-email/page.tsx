import type { Metadata } from "next";
import { Suspense } from "react";
import { VerificationEmail } from "@/features/auth/verification-email";
import {
  extraireJetonVerification,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";

export const metadata: Metadata = {
  title: "Vérifier votre adresse e-mail",
  description:
    "Confirmez votre adresse e-mail pour sécuriser l'accès à votre établissement.",
};

async function ContenuVerification({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  const token = extraireJetonVerification(await searchParams);
  return <VerificationEmail token={token} />;
}

export default function VerifierEmailPage({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Vérification d&apos;e-mail
          </p>
          <h1 className="text-heading font-semibold">
            Vérifier votre adresse e-mail
          </h1>
          <p className="text-body text-neutral-700">
            Confirmez votre adresse e-mail pour sécuriser l&apos;accès à votre
            établissement.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <Suspense
            fallback={
              <p className="text-small text-neutral-700">
                Vérification en cours…
              </p>
            }
          >
            <ContenuVerification searchParams={searchParams} />
          </Suspense>
        </section>
      </div>
    </main>
  );
}
