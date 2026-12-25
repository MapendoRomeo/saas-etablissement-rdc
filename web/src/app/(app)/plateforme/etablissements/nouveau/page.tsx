import type { Metadata } from "next";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { FormulaireProvisionnement } from "@/features/plateforme/formulaire-provisionnement";

/* Provisionnement d'un établissement et de son administrateur initial
 * (US-05-01, FR-SAAS-001..003, FR-SAAS-011, UX-PLAT-01) : l'administrateur
 * de plateforme crée le tenant en état « En configuration » et déclenche
 * l'invitation expirante de son premier administrateur. Le jeton d'activation
 * n'est jamais affiché. */

export const metadata: Metadata = {
  title: "Créer un établissement",
  description:
    "Provisionnez un établissement en état de configuration et invitez son administrateur initial.",
};

export default function NouvelEtablissementPage() {
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage titre="Créer un établissement" />
      <FormulaireProvisionnement />
    </CorpsPage>
  );
}
