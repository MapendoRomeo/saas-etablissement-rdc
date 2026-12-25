import type { Metadata } from "next";
import { CorpsPage } from "@/components/patterns/page";
import { EditeurRolePersonnalise } from "@/features/roles/editeur-role-personnalise";

/* Création d'un rôle personnalisé (US-03-02, FR-IAM-005, UX-IAM-05) :
 * l'administrateur nomme le rôle, lui donne un code et sélectionne des
 * permissions de tenant dont la portée (« Établissement ») est affichée. */

export const metadata: Metadata = {
  title: "Nouveau rôle personnalisé",
  description:
    "Composez un rôle personnalisé à partir des permissions de votre établissement.",
};

export default function NouveauRolePersonnalisePage() {
  return (
    <CorpsPage largeur="fiche">
      <EditeurRolePersonnalise />
    </CorpsPage>
  );
}
