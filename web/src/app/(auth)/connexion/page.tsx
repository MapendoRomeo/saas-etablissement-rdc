import type { Metadata } from "next";
import { LoginForm } from "@/features/auth/login-form";

/* Connexion e-mail + mot de passe (US-02-02, UX-AUTH-01). */

export const metadata: Metadata = {
  title: "Connexion",
  description:
    "Connectez-vous à votre espace établissement avec votre adresse e-mail et votre mot de passe.",
};

export default function ConnexionPage() {
  return <LoginForm />;
}
