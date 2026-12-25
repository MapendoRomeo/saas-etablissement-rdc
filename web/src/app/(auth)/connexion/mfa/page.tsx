import type { Metadata } from "next";
import { VerificationMfa } from "@/features/auth/verification-mfa";

/* Second facteur à la connexion (US-02-08, UX-AUTH-04, FR-AUTH-006). */

export const metadata: Metadata = {
  title: "Vérification en deux étapes",
  description:
    "Saisissez le code généré par votre application d'authentification pour terminer la connexion.",
};

export default function VerificationMfaPage() {
  return <VerificationMfa />;
}
