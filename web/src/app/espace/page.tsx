import type { Metadata } from "next";
import { EspaceTenant } from "@/features/auth/espace-tenant";

/* Espace de l'établissement courant (US-02-04, UX-AUTH-02) : porte d'entrée
 * après connexion ou sélection ; les modules métier y seront ajoutés par les
 * épopées suivantes. */

export const metadata: Metadata = {
  title: "Espace établissement",
  description: "Votre espace de travail pour l'établissement sélectionné.",
};

export default function EspacePage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-lg flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Espace établissement
          </p>
          <h1 className="text-heading font-semibold">Votre espace</h1>
          <p className="text-body text-neutral-700">
            Vous travaillez dans l&apos;établissement sélectionné.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <EspaceTenant />
        </section>
      </div>
    </main>
  );
}
