import type { Metadata } from "next";
import { SessionsAppareils } from "@/features/compte/sessions-appareils";

/* Sessions et appareils (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08) :
 * l'utilisateur consulte ses sessions actives et révoque un accès qu'il ne
 * reconnaît pas. Seules les sessions de l'utilisateur connecté sont listées. */

export const metadata: Metadata = {
  title: "Sessions et appareils",
  description:
    "Consultez les appareils connectés à votre compte et révoquez un accès que vous ne reconnaissez pas.",
};

export default function SessionsPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Mon compte
          </p>
          <h1 className="text-heading font-semibold">Sessions et appareils</h1>
          <p className="text-body text-neutral-700">
            Consultez les appareils connectés à votre compte et coupez un accès
            que vous ne reconnaissez pas.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <SessionsAppareils />
        </section>
      </div>
    </main>
  );
}
