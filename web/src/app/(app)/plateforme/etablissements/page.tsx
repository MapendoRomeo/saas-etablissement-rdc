import type { Metadata } from "next";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { ListeEtablissements } from "@/features/plateforme/liste-etablissements";

/* Cycle de vie des établissements de la plateforme (US-05-02, FR-SAAS-004,
 * FR-SAAS-005, UX-PLT-04) : l'administrateur de plateforme consulte les
 * établissements et applique une transition motivée (activer, suspendre,
 * réactiver, archiver). Chaque changement est audité ; la suspension et
 * l'archivage révoquent les sessions actives. */

export const metadata: Metadata = {
  title: "Établissements de la plateforme",
  description:
    "Consultez les établissements et pilotez leur cycle de vie : activation, suspension, réactivation et archivage motivés.",
};

export default function EtablissementsPlateformePage() {
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Établissements de la plateforme" />
      <ListeEtablissements />
    </CorpsPage>
  );
}
