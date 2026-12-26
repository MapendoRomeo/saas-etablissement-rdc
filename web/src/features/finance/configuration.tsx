"use client";

/** Configuration des finances : frais, catégories d'élèves, encaissement, règles. */

import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { useAnnee, usePermissions } from "@/lib/session";
import { ConfigurationCaisse } from "@/features/cash/configuration-caisse";
import {
  CategoriesEleves,
  GrilleFrais,
} from "@/features/finance/grille-frais";
import { ReglesFinances } from "@/features/finance/reglages";

export function EcranConfigurationFinances() {
  const { annee } = useAnnee();
  const { peutUn } = usePermissions();
  return (
    <CorpsPage>
      <EntetePage titre="Frais scolaires" precision={annee?.name} />
      <Onglets
        libelle="Configuration des finances"
        onglets={[
          { cle: "frais", libelle: "Frais", contenu: <GrilleFrais /> },
          {
            cle: "categories",
            libelle: "Catégories d'élèves",
            contenu: <CategoriesEleves />,
          },
          // Une famille lit la grille des frais, pas l'organisation des caisses.
          ...(peutUn(["fee.manage", "payment.create", "expense.read"])
            ? [
                {
                  cle: "encaissement",
                  libelle: "Encaissement",
                  contenu: <ConfigurationCaisse />,
                },
              ]
            : []),
          ...(peutUn([
            "fee.manage",
            "payment.create",
            "expense.read",
            "tenant.settings.update",
          ])
            ? [{ cle: "regles", libelle: "Règles", contenu: <ReglesFinances /> }]
            : []),
        ]}
      />
    </CorpsPage>
  );
}
