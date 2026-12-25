import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Horaires } from "./horaires";
import { Salles } from "./salles";

/** Cadre de l'emploi du temps : heures de cours et salles (US-09-01). */
export function EcranSalles() {
  return (
    <CorpsPage>
      <EntetePage
        titre="Horaires et salles"
        contexte="Le cadre des emplois du temps de l'établissement"
      />
      <Onglets
        libelle="Horaires et salles"
        onglets={[
          { cle: "horaires", libelle: "Horaires", contenu: <Horaires /> },
          { cle: "salles", libelle: "Salles", contenu: <Salles /> },
        ]}
      />
    </CorpsPage>
  );
}
