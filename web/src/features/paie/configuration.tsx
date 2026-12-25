"use client";

import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { OngletAvances } from "@/features/paie/avances";
import { OngletEmployes } from "@/features/paie/employes";
import { OngletRubriques } from "@/features/paie/rubriques";
import { OngletVariables } from "@/features/paie/variables";
import { usePermissions } from "@/lib/session";

/** Ce que la paie applique : rubriques, contrats, avances et mois. */
export function EcranRubriquesAvances() {
  const { peut } = usePermissions();
  return (
    <CorpsPage>
      <EntetePage
        titre="Éléments de paie"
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
          ...(peut("payroll.create")
            ? [
                {
                  cle: "variables",
                  libelle: "Absences et heures",
                  contenu: <OngletVariables />,
                },
              ]
            : []),
        ]}
      />
    </CorpsPage>
  );
}
