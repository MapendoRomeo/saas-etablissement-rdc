import type { Metadata } from "next";
import { Suspense } from "react";
import { FicheUtilisateur } from "@/features/utilisateurs/fiche-utilisateur";

/* Fiche d'un utilisateur (US-03-05, FR-IAM-011, FR-IAM-013, FR-IAM-015,
 * UX-IAM-03) : identité et statut, onglets Rôles, Sessions (révocation
 * immédiate) et Audit, actions de désactivation et d'archivage logiques. */

export const metadata: Metadata = {
  title: "Fiche utilisateur",
  description:
    "Consultez la fiche d'un utilisateur, ses sessions actives et gérez son cycle de vie.",
};

type PageProps = { params: Promise<{ id: string }> };

async function ContenuFiche({ params }: PageProps) {
  const { id } = await params;
  return <FicheUtilisateur userId={id} />;
}

export default function FicheUtilisateurPage({ params }: PageProps) {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">Fiche utilisateur</h1>
          <p className="text-body text-neutral-700">
            Consultez l&apos;identité, les sessions actives et l&apos;état du
            compte. La désactivation et l&apos;archivage révoquent les sessions
            et sont audités sans perdre l&apos;historique.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <Suspense
            fallback={
              <p role="status" className="text-small text-neutral-700">
                Chargement de la fiche utilisateur…
              </p>
            }
          >
            <ContenuFiche params={params} />
          </Suspense>
        </section>
      </div>
    </main>
  );
}
