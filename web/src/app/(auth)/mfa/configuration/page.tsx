import type { Metadata } from "next";
import { ConfigurationMfa } from "@/features/auth/configuration-mfa";

/* Configuration de l'authentification multifacteur TOTP (US-02-08,
 * UX-AUTH-03, FR-AUTH-006) : carte centrée, une seule colonne sur mobile.
 * Accessible depuis l'espace (compte connecté) ou depuis la connexion d'un
 * rôle sensible sans MFA (ticket d'enrôlement court en sessionStorage). */

export const metadata: Metadata = {
  title: "Authentification multifacteur",
  description:
    "Configurez l'authentification multifacteur pour renforcer la sécurité de votre compte.",
};

export default function ConfigurationMfaPage() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-md flex-col gap-6 px-4 py-10 md:py-16">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">Sécurité</p>
          <h1 className="text-heading font-semibold">
            Authentification multifacteur
          </h1>
          <p className="text-body text-neutral-700">
            Renforcez la sécurité de votre compte avec une application
            d&apos;authentification.
          </p>
        </header>

        <section className="rounded-md border border-neutral-200 bg-surface p-6 shadow-elevation-1">
          <ConfigurationMfa />
        </section>
      </div>
    </main>
  );
}
