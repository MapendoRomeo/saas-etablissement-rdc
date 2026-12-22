import type { Metadata } from "next";
import { Suspense } from "react";
import { JournalAudit } from "@/features/audit/journal-audit";

/* Journal d'audit (US-03-07, FR-AUD-001..004, UX-IAM-07) : l'administrateur
 * consulte en lecture seule les changements d'accès (attributions et retraits
 * de rôle, cycle de vie des comptes, rôles personnalisés, exports) avec
 * filtres, panneau de détail et export CSV journalisé. `?cible=<userId>`
 * présélectionne le filtre sur un membre depuis sa fiche. */

export const metadata: Metadata = {
  title: "Journal d'audit",
  description:
    "Consultez les changements d'accès et les événements de sécurité de votre établissement, filtrez-les et exportez-les en CSV si vous y êtes autorisé.",
};

type PageProps = {
  searchParams?: Promise<{ cible?: string | string[] }>;
};

async function ContenuAudit({ searchParams }: PageProps) {
  const recherche = searchParams ? await searchParams : {};
  const cible =
    typeof recherche.cible === "string" ? recherche.cible : undefined;
  return <JournalAudit cibleInitiale={cible} />;
}

export default function AuditPage({ searchParams }: PageProps) {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-6xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">Journal d&apos;audit</h1>
          <p className="text-body text-neutral-700">
            Consultez qui a modifié quel accès, quand et dans quelle portée.
            Les entrées sont filtrées par établissement et par permission
            (<code>audit.read</code>), et ne peuvent jamais être modifiées ni
            supprimées.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <Suspense
            fallback={
              <p role="status" className="text-small text-neutral-700">
                Chargement du journal d&apos;audit…
              </p>
            }
          >
            <ContenuAudit searchParams={searchParams} />
          </Suspense>
        </section>
      </div>
    </main>
  );
}
