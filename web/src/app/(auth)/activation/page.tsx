import type { Metadata } from "next";
import { Suspense } from "react";
import { CircleAlert } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { ActivationForm } from "@/features/auth/activation-form";
import {
  extraireJetonInvitation,
  type ParametresRecherche,
} from "@/features/auth/invitation-token";

export const metadata: Metadata = {
  title: "Activer votre invitation",
  description:
    "Définissez le mot de passe de votre compte pour rejoindre votre établissement.",
};

async function ContenuActivation({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  const token = extraireJetonInvitation(await searchParams);

  if (!token) {
    return (
      <EmptyState
        icon={CircleAlert}
        title="Lien d'activation incomplet"
        description="Ce lien ne contient pas de jeton d'invitation. Ouvrez le lien exact transmis par votre établissement."
      />
    );
  }

  return <ActivationForm token={token} />;
}

export default function ActivationPage({
  searchParams,
}: {
  searchParams: Promise<ParametresRecherche>;
}) {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Activation de compte
          </p>
          <h1 className="text-heading font-semibold">
            Activer votre invitation
          </h1>
          <p className="text-body text-neutral-700">
            Choisissez le mot de passe qui protégera l&apos;accès à votre
            établissement.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <Suspense
            fallback={
              <p className="text-small text-neutral-700">
                Chargement du formulaire…
              </p>
            }
          >
            <ContenuActivation searchParams={searchParams} />
          </Suspense>
        </section>
      </div>
    </main>
  );
}
