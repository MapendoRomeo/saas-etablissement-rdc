"use client";

import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { usePermissions } from "@/lib/session";
import { AnnoncesNotifications } from "./annonces";
import { BoiteNotifications } from "./boite";
import { PreferencesNotifications } from "./preferences";

export function EcranNotifications() {
  const { peut } = usePermissions();
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Notifications" />
      <Onglets
        libelle="Notifications"
        onglets={[
          { cle: "boite", libelle: "Boîte", contenu: <BoiteNotifications /> },
          ...(peut("notification.send")
            ? [
                {
                  cle: "annonces",
                  libelle: "Annonces",
                  contenu: <AnnoncesNotifications />,
                },
              ]
            : []),
          {
            cle: "preferences",
            libelle: "Préférences",
            contenu: <PreferencesNotifications />,
          },
        ]}
      />
    </CorpsPage>
  );
}
