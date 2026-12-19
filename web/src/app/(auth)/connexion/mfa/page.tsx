import type { Metadata } from "next";
import { VerificationMfa } from "@/features/auth/verification-mfa";

/* Vérification du second facteur à la connexion (US-02-08, UX-AUTH-04,
 * FR-AUTH-006) : carte centrée, une seule colonne sur mobile. */

export const metadata: Metadata = {
  title: "Vérification en deux étapes",
  description:
    "Saisissez le code généré par votre application d'authentification pour terminer la connexion.",
};

export default function VerificationMfaPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Vérification
          </p>
          <h1 className="text-heading font-semibold">
            Vérification en deux étapes
          </h1>
          <p className="text-body text-neutral-700">
            Saisissez le code à 6 chiffres généré par votre application
            d&apos;authentification, ou utilisez un code de secours.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <VerificationMfa />
        </section>
      </div>
    </main>
  );
}
