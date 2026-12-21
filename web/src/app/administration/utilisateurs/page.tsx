import type { Metadata } from "next";
import { ListeUtilisateurs } from "@/features/utilisateurs/liste-utilisateurs";

/* Liste des utilisateurs (US-03-05, FR-IAM-001, FR-IAM-011, UX-IAM-01) :
 * l'administrateur consulte les membres de l'établissement, leurs statuts et
 * les invitations en attente, puis ouvre une fiche ou invite un utilisateur. */

export const metadata: Metadata = {
  title: "Utilisateurs",
  description:
    "Consultez les utilisateurs de votre établissement, leur statut et les invitations en attente.",
};

export default function UtilisateursPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">Utilisateurs</h1>
          <p className="text-body text-neutral-700">
            Gérez le cycle de vie des comptes de votre établissement : invitez
            un utilisateur, désactivez ou archivez un accès sans perdre
            l&apos;historique ni l&apos;audit.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <ListeUtilisateurs />
        </section>
      </div>
    </main>
  );
}
