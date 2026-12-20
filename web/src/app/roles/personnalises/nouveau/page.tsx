import type { Metadata } from "next";
import { EditeurRolePersonnalise } from "@/features/roles/editeur-role-personnalise";

/* Création d'un rôle personnalisé (US-03-02, FR-IAM-005, UX-IAM-05) :
 * l'administrateur nomme le rôle, lui donne un code et sélectionne des
 * permissions de tenant dont la portée (« Établissement ») est affichée. */

export const metadata: Metadata = {
  title: "Nouveau rôle personnalisé",
  description:
    "Composez un rôle personnalisé à partir des permissions de votre établissement.",
};

export default function NouveauRolePersonnalisePage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">
            Nouveau rôle personnalisé
          </h1>
          <p className="text-body text-neutral-700">
            Un rôle personnalisé combine uniquement des permissions de tenant,
            avec une portée limitée à votre établissement. La création est
            auditée.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <EditeurRolePersonnalise />
        </section>
      </div>
    </main>
  );
}
