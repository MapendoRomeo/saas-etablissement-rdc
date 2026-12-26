import type { Metadata } from "next";
import { FormulaireInscription } from "@/features/demandes/formulaire-inscription";

/* Une école demande son inscription, sans compte (FR-SAAS-001, UX-PLT-01). */

export const metadata: Metadata = {
  title: "Inscrire mon école",
  description:
    "Demandez l'inscription de votre école : la plateforme étudie votre demande et vous répond par e-mail.",
};

export default function InscriptionEcolePage() {
  return <FormulaireInscription />;
}
