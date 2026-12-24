import type { Metadata } from "next";
import { ListeEtablissements } from "@/features/plateforme/liste-etablissements";

/* Cycle de vie des établissements de la plateforme (US-05-02, FR-SAAS-004,
 * FR-SAAS-005, UX-PLT-04) : l'administrateur de plateforme consulte les
 * établissements et applique une transition motivée (activer, suspendre,
 * réactiver, archiver). Chaque changement est audité ; la suspension et
 * l'archivage révoquent les sessions actives. */

export const metadata: Metadata = {
  title: "Établissements de la plateforme",
  description:
    "Consultez les établissements et pilotez leur cycle de vie : activation, suspension, réactivation et archivage motivés.",
};

export default function EtablissementsPlateformePage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Plateforme
          </p>
          <h1 className="text-heading font-semibold">
            Établissements de la plateforme
          </h1>
          <p className="text-body text-neutral-700">
            Consultez le statut des établissements et appliquez un changement
            d&apos;état motivé. Une suspension ou un archivage révoque
            immédiatement les sessions actives ; les données sont conservées.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <ListeEtablissements />
        </section>
      </div>
    </main>
  );
}
