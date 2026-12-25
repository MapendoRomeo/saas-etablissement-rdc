"use client";

import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { OngletAvances } from "@/features/paie/avances";
import { OngletEmployes } from "@/features/paie/employes";
import { OngletRubriques } from "@/features/paie/rubriques";

/** Ce que la paie applique : rubriques, contrats et avances. */
export function EcranRubriquesAvances() {
  return (
    <CorpsPage>
      <EntetePage
        titre="Rubriques et avances"
        parent={{ href: "/personnel/paie", libelle: "Paie" }}
      />
      <Onglets
        libelle="Éléments de paie"
        onglets={[
          {
            cle: "rubriques",
            libelle: "Rubriques",
            contenu: <OngletRubriques />,
          },
          {
            cle: "contrats",
            libelle: "Par employé",
            contenu: <OngletEmployes />,
          },
          { cle: "avances", libelle: "Avances", contenu: <OngletAvances /> },
        ]}
      />
    </CorpsPage>
  );
}
