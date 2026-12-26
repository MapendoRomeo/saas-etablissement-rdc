import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { FicheUtilisateur } from "@/features/utilisateurs/fiche-utilisateur";

/* Fiche d'un utilisateur (US-03-05, US-03-06, FR-IAM-003, FR-IAM-011,
 * FR-IAM-013, FR-IAM-015, UX-IAM-03/06) : identité et statut, onglets Rôles
 * (attribution et retrait avec effet immédiat, `?role=…` présélectionne le
 * rôle dans le dialogue d'attribution), Sessions (révocation immédiate) et
 * Audit, actions de désactivation et d'archivage logiques. */

export const metadata: Metadata = {
  title: "Fiche utilisateur",
  description:
    "Consultez la fiche d'un utilisateur, attribuez ou retirez ses rôles, consultez ses sessions actives et gérez son cycle de vie.",
};

type PageProps = {
  params: Promise<{ id: string }>;
  searchParams?: Promise<{ role?: string | string[] }>;
};

async function ContenuFiche({ params, searchParams }: PageProps) {
  const { id } = await params;
  const recherche = searchParams ? await searchParams : {};
  const roleInitial =
    typeof recherche.role === "string" ? recherche.role : undefined;
  return <FicheUtilisateur userId={id} roleInitial={roleInitial} />;
}

export default function FicheUtilisateurPage({
  params,
  searchParams,
}: PageProps) {
  return (
    <CorpsPage largeur="fiche">
      <Suspense
        fallback={
          <SkeletonTable rows={5} label="Chargement de la fiche utilisateur…" />
        }
      >
        <ContenuFiche params={params} searchParams={searchParams} />
      </Suspense>
    </CorpsPage>
  );
}
