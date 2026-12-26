import type { Metadata } from "next";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { FormulaireInvitation } from "@/features/utilisateurs/formulaire-invitation";

/* Invitation d'un utilisateur (US-03-05, FR-IAM-001, UX-IAM-02) :
 * l'administrateur invite une adresse e-mail à rejoindre l'établissement avec
 * un rôle donné. Le lien d'activation part uniquement par e-mail et la page
 * ne révèle jamais si l'adresse correspond déjà à un compte. */

export const metadata: Metadata = {
  title: "Inviter un utilisateur",
  description:
    "Invitez un utilisateur à rejoindre votre établissement avec un rôle donné.",
};

export default function InviterUtilisateurPage() {
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage titre="Inviter un utilisateur" />
      <FormulaireInvitation />
    </CorpsPage>
  );
}
