import type { Metadata } from "next";
import { Suspense } from "react";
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
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">
            Modifier le rôle personnalisé
          </h1>
          <p className="text-body text-neutral-700">
            Ajustez les permissions de tenant du rôle ; la modification est
            auditée. Un rôle utilisé peut être désactivé mais sa suppression
            exige la saisie exacte de son code.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <Suspense
            fallback={
              <p role="status" className="text-small text-neutral-700">
                Chargement du rôle personnalisé…
              </p>
            }
          >
            <ContenuEdition params={params} />
          </Suspense>
        </section>
      </div>
    </main>
  );
}
