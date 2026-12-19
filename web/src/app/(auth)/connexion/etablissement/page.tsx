import type { Metadata } from "next";
import { EtablissementSelector } from "@/features/auth/etablissement-selector";

/* Choix / bascule d'établissement (US-02-04, UX-AUTH-02) : liste de cartes
 * pleine largeur (une colonne sur mobile) et action de déconnexion. */

export const metadata: Metadata = {
  title: "Choisir un établissement",
  description:
    "Choisissez l'établissement dans lequel vous souhaitez travailler.",
};

export default function ChoixEtablissementPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-lg flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Établissement
          </p>
          <h1 className="text-heading font-semibold">
            Choisissez votre établissement
          </h1>
          <p className="text-body text-neutral-700">
            Sélectionnez l&apos;établissement dans lequel vous souhaitez
            travailler.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <EtablissementSelector />
        </section>
      </div>
    </main>
  );
}
