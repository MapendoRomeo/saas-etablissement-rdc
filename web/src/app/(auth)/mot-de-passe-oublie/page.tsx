import type { Metadata } from "next";
import { MotDePasseOublieForm } from "@/features/auth/mot-de-passe-oublie";

/* Mot de passe oublié (US-02-07, UX-AUTH-05) : la réponse est toujours
 * générique. */

export const metadata: Metadata = {
  title: "Mot de passe oublié",
  description:
    "Recevez un lien pour réinitialiser le mot de passe de votre compte.",
};

export default function MotDePasseOubliePage() {
  return <MotDePasseOublieForm />;
}
