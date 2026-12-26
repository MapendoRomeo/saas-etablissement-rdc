import type { Metadata } from "next";
import { Suspense } from "react";
import { CorpsPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { EditeurRolePersonnalise } from "@/features/roles/editeur-role-personnalise";

/* Modification d'un rôle personnalisé (US-03-02, FR-IAM-005, UX-IAM-05) :
 * l'administrateur ajuste le nom, la description et les permissions de
 * tenant ; le code reste immuable. Un rôle utilisé peut être désactivé mais
 * sa suppression exige la saisie exacte de son code. */

export const metadata: Metadata = {
  title: "Modifier un rôle personnalisé",
  description:
    "Modifiez les permissions d'un rôle personnalisé de votre établissement.",
};

type PageProps = { params: Promise<{ id: string }> };

async function ContenuEdition({ params }: PageProps) {
  const { id } = await params;
  return <EditeurRolePersonnalise roleId={id} />;
}

export default function ModifierRolePersonnalisePage({ params }: PageProps) {
  return (
    <CorpsPage largeur="fiche">
      <Suspense
        fallback={
          <SkeletonTable
            rows={6}
            columns={2}
            label="Chargement du rôle personnalisé…"
          />
        }
      >
        <ContenuEdition params={params} />
      </Suspense>
    </CorpsPage>
  );
}
