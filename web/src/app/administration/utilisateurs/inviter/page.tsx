import type { Metadata } from "next";
import { FormulaireInvitation } from "@/features/utilisateurs/formulaire-invitation";

/* Invitation d'un utilisateur (US-03-05, FR-IAM-001, UX-IAM-02) :
 * l'administrateur invite une adresse e-mail à rejoindre l'établissement avec
 * un rôle donné. Le lien d'activation part uniquement par e-mail et la page
 * ne révèle jamais si l'adresse correspond déjà à un compte. */

export const metadata: Metadata = {
  title: "Inviter un utilisateur",
  description:
    "Invitez un utilisateur à rejoindre votre établissement avec un rôle donné.",
};

export default function InviterUtilisateurPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">Inviter un utilisateur</h1>
          <p className="text-body text-neutral-700">
            Envoyez une invitation par e-mail. Le lien d&apos;activation est
            valable pour une durée limitée et n&apos;est jamais affiché ici.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <FormulaireInvitation />
        </section>
      </div>
    </main>
  );
}
