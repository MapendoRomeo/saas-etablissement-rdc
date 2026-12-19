import type { Metadata } from "next";
import Link from "next/link";
import { MotDePasseOublieForm } from "@/features/auth/mot-de-passe-oublie";

/* Mot de passe oublié (US-02-07, UX-AUTH-05) : formulaire de demande avec
 * réponse générique, une seule colonne, carte centrée. */

export const metadata: Metadata = {
  title: "Mot de passe oublié",
  description:
    "Recevez un lien pour réinitialiser le mot de passe de votre compte.",
};

export default function MotDePasseOubliePage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Réinitialisation
          </p>
          <h1 className="text-heading font-semibold">Mot de passe oublié</h1>
          <p className="text-body text-neutral-700">
            Saisissez l&apos;adresse e-mail de votre compte : si elle correspond
            à un compte actif, vous recevrez un lien de réinitialisation.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <MotDePasseOublieForm />
        </section>

        <p className="text-small text-neutral-700">
          <Link
            href="/connexion"
            className="font-medium text-brand-700 underline-offset-4 hover:underline focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus"
          >
            Retour à la connexion
          </Link>
        </p>
      </div>
    </main>
  );
}
