import type { Metadata } from "next";
import { CorpsPage } from "@/components/patterns/page";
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
    <CorpsPage>
      <ListeUtilisateurs />
    </CorpsPage>
  );
}
