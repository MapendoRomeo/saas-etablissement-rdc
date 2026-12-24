import type { Metadata } from "next";
import { FormulaireProvisionnement } from "@/features/plateforme/formulaire-provisionnement";

/* Provisionnement d'un établissement et de son administrateur initial
 * (US-05-01, FR-SAAS-001..003, FR-SAAS-011, UX-PLAT-01) : l'administrateur
 * de plateforme crée le tenant en état « En configuration » et déclenche
 * l'invitation expirante de son premier administrateur. Le jeton d'activation
 * n'est jamais affiché. */

export const metadata: Metadata = {
  title: "Créer un établissement",
  description:
    "Provisionnez un établissement en état de configuration et invitez son administrateur initial.",
};

export default function NouvelEtablissementPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Plateforme
          </p>
          <h1 className="text-heading font-semibold">Créer un établissement</h1>
          <p className="text-body text-neutral-700">
            Renseignez l&apos;établissement et l&apos;administrateur initial.
            Le tenant est créé en état « En configuration » et l&apos;invitation
            expirante part uniquement par e-mail.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <FormulaireProvisionnement />
        </section>
      </div>
    </main>
  );
}
