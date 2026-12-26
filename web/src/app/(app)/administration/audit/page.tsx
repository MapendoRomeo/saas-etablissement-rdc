import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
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
    <CorpsPage>
      <Suspense
        fallback={
          <SkeletonTable rows={8} label="Chargement du journal d'audit…" />
        }
      >
        <ContenuAudit searchParams={searchParams} />
      </Suspense>
    </CorpsPage>
  );
}
