"use client";

import { Alerte } from "@/components/patterns/alerte";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { CopiesDesDonnees } from "@/features/donnees-ecole/copies";
import { useSession } from "@/lib/session/session";

/** Configuration, Données de l'école : réservée à son propriétaire. */
export function DonneesDeLEcole() {
  const { is_owner: proprietaire } = useSession();
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Données de l'école"
        precision="Elles vous appartiennent. Emportez-en une copie complète quand vous voulez."
      />
      {proprietaire ? (
        <CopiesDesDonnees base="/school/data-exports" />
      ) : (
        <Alerte ton="info" titre="Réservé au propriétaire de l'école">
          Lui seul peut demander et recevoir la copie complète des données.
        </Alerte>
      )}
    </CorpsPage>
  );
}
