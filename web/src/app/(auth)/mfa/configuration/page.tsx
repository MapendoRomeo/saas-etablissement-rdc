import type { Metadata } from "next";
import { ConfigurationMfa } from "@/features/auth/configuration-mfa";

/* Configuration du second facteur (US-02-08, UX-AUTH-03, FR-AUTH-006), depuis
 * l'espace ou depuis la connexion d'un rôle sensible sans MFA (ticket court en
 * sessionStorage). */

export const metadata: Metadata = {
  title: "Authentification multifacteur",
  description:
    "Configurez l'authentification multifacteur pour renforcer la sécurité de votre compte.",
};

export default function ConfigurationMfaPage() {
  return <ConfigurationMfa />;
}
