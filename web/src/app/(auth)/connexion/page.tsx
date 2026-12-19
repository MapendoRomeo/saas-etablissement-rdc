import type { Metadata } from "next";
import { LoginForm } from "@/features/auth/login-form";

/* Connexion e-mail + mot de passe (US-02-02, UX-AUTH-01) : carte centrée,
 * une seule colonne sur mobile. Le lien « Mot de passe oublié ? » mène au
 * parcours de réinitialisation (US-02-07, UX-AUTH-05). */

export const metadata: Metadata = {
  title: "Connexion",
  description:
    "Connectez-vous à votre espace établissement avec votre adresse e-mail et votre mot de passe.",
};

export default function ConnexionPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">Connexion</p>
          <h1 className="text-heading font-semibold">Bienvenue</h1>
          <p className="text-body text-neutral-700">
            Connectez-vous à votre espace.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <LoginForm />
        </section>

        <p className="text-small text-neutral-700">
          Accès parent : demandez votre invitation à l&apos;école.
        </p>
      </div>
    </main>
  );
}
