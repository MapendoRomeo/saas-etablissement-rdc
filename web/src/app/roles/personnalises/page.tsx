import type { Metadata } from "next";
import { RolesPersonnalises } from "@/features/roles/roles-personnalises";

/* Rôles personnalisés de l'établissement (US-03-02, FR-IAM-005,
 * UX-IAM-04) : l'administrateur consulte les rôles qu'il a composés à
 * partir des permissions de tenant, leur portée (« Établissement »), leur
 * état et leur utilisation. */

export const metadata: Metadata = {
  title: "Rôles personnalisés",
  description:
    "Composez des rôles personnalisés à partir des permissions de votre établissement pour adapter les accès aux besoins de l'école.",
};

export default function RolesPersonnalisesPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">Rôles personnalisés</h1>
          <p className="text-body text-neutral-700">
            Rôles composés par votre établissement à partir des permissions de
            tenant. Leur portée est limitée à l&apos;établissement ; un rôle
            utilisé peut être désactivé mais pas supprimé sans contrôle.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <RolesPersonnalises />
        </section>
      </div>
    </main>
  );
}
