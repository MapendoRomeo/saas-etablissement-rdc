"use client";

import * as React from "react";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { Initiales } from "@/components/patterns/initiales";
import {
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { nomDepuisEmail } from "@/features/utilisateurs/identite-utilisateur";
import { DomainesDuRole } from "@/features/roles/droits-lisibles";
import { SessionsAppareils } from "@/features/compte/sessions-appareils";
import {
  choisirApparence,
  lireApparence,
  type Apparence,
} from "@/lib/session/apparence";
import { useSession } from "@/lib/session/session";
import { nomAffiche } from "@/lib/session/types";

const APPARENCES: readonly { valeur: Apparence; libelle: string }[] = [
  { valeur: "systeme", libelle: "Comme l'appareil" },
  { valeur: "clair", libelle: "Claire" },
  { valeur: "sombre", libelle: "Sombre" },
];

/** L'apparence vit sur `<html>` : on la lit là, jamais au rendu du serveur. */
function suivreApparence(surChangement: () => void) {
  const observateur = new MutationObserver(surChangement);
  observateur.observe(document.documentElement, {
    attributeFilter: ["data-theme"],
  });
  return () => observateur.disconnect();
}

function ChoixApparence() {
  const apparence = React.useSyncExternalStore<Apparence | null>(
    suivreApparence,
    lireApparence,
    () => null,
  );
  return (
    <ChoixSegmente
      libelle="Apparence"
      segments={APPARENCES}
      valeur={apparence}
      surChangement={(valeur) => choisirApparence(valeur as Apparence)}
    />
  );
}

/**
 * Mon compte : qui je suis pour l'application, ce que mes rôles m'ouvrent, et
 * les appareils où mon compte est ouvert. Tout vient de la session, sauf les
 * appareils.
 */
export function MonCompte() {
  const session = useSession();
  const nom = nomAffiche(session);
  const roles = [
    session.is_owner ? "Propriétaire" : null,
    ...session.roles.map((role) => role.name),
  ].filter(Boolean);

  return (
    <>
      <EntetePage
        titre="Mon compte"
        precision={session.person ? nom : undefined}
        avant={
          <Initiales
            nom={session.person ? nom : nomDepuisEmail(session.user.email)}
            taille="lg"
          />
        }
        contexte={session.user.email}
      />

      <div className="grid gap-x-16 gap-y-10 lg:grid-cols-2">
        <SectionPage titre="Profil">
          <ListeDefinitions
            elements={[
              { libelle: "Nom", valeur: session.person?.display_name },
              { libelle: "Établissement", valeur: session.tenant.name },
              {
                libelle: roles.length > 1 ? "Rôles" : "Rôle",
                valeur: roles.join(", "),
              },
              {
                libelle: "Apparence",
                valeur: (
                  <div className="max-md:mt-1.5 md:-my-2">
                    <ChoixApparence />
                  </div>
                ),
              },
            ]}
          />
        </SectionPage>
        {session.permissions.length > 0 ? (
          <SectionPage
            titre="Ce que mon rôle m'ouvre"
            aide="Le nombre de droits par domaine. Pour en changer, adressez-vous à votre direction."
            className="mt-0!"
          >
            <DomainesDuRole
              permissions={session.permissions}
              libelle="Domaines ouverts par mes rôles"
              className="gap-2"
            />
          </SectionPage>
        ) : null}
      </div>

      <SessionsAppareils integre />
    </>
  );
}
