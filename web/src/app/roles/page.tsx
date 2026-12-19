import type { Metadata } from "next";
import { RolesSysteme } from "@/features/roles/roles-systeme";

/* Rôles système et permissions (US-03-01, FR-IAM-004, FR-IAM-012, PRD § 9) :
 * l'administrateur consulte les rôles système de l'établissement, fournis
 * prêts à l'emploi avec leurs permissions non modifiables. */

export const metadata: Metadata = {
  title: "Rôles système",
  description:
    "Consultez les rôles système fournis à votre établissement et les permissions associées.",
};

export default function RolesPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Administration
          </p>
          <h1 className="text-heading font-semibold">Rôles système</h1>
          <p className="text-body text-neutral-700">
            Rôles fournis prêts à l&apos;emploi pour votre établissement et
            permissions associées. Ces rôles ne sont pas modifiables par
            l&apos;établissement.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <RolesSysteme />
        </section>
      </div>
    </main>
  );
}
