"use client";

import { ShieldCheck, UserPlus } from "lucide-react";
import {
  TableauListe,
  useListe,
  type FiltreListe,
} from "@/components/patterns/liste";
import { EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { SOUS_LE_NOM, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import {
  ROUTE_BFF_ROLES,
  ROUTE_BFF_ROLES_PERSONNALISES,
} from "@/lib/api/roles";
import {
  ROUTE_BFF_UTILISATEURS,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import { naviguerVers } from "@/lib/navigation";
import { SiPermission, usePermissions } from "@/lib/session/session";
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { momentLisible } from "@/features/compte/moments";
import { StatutUtilisateurListe } from "@/features/utilisateurs/badge-statut-utilisateur";
import { IdentiteUtilisateur } from "@/features/utilisateurs/identite-utilisateur";
import { Invitations } from "@/features/utilisateurs/invitations";

/**
 * Liste des utilisateurs de l'établissement (US-03-05, FR-IAM-001, FR-IAM-011,
 * UX-IAM-01).
 *
 * Les membres (nom, adresse, rôles, statut, dernière connexion) se cherchent, se
 * filtrent et se trient sur le serveur, page par page ; toute la ligne mène à la
 * fiche, où rôles et portées se gèrent avec effet immédiat (US-03-06). Les
 * invitations sans réponse tiennent à côté. Une session invalide ramène à la
 * connexion ; un manque de permission est expliqué.
 */

const FILTRE_STATUT: FiltreListe = {
  cle: "status",
  libelle: "Filtrer par statut",
  options: [
    { libelle: "Actif", valeur: "active" },
    { libelle: "Invité", valeur: "invited" },
    { libelle: "Désactivé", valeur: "suspended" },
    { libelle: "Archivé", valeur: "archived" },
  ],
};

type RolesNommes = { roles: { code: string; name: string }[] };

/** Les rôles de l'école, système et personnalisés, tels qu'ils s'y nomment. */
function useFiltreRole(): FiltreListe {
  const { peut } = usePermissions();
  const lisible = peut("role.read");
  const options = { fraicheur: 5 * 60_000 };
  const systeme = useLecture<RolesNommes>(
    lisible ? ROUTE_BFF_ROLES : null,
    options,
  );
  const personnalises = useLecture<RolesNommes>(
    lisible ? ROUTE_BFF_ROLES_PERSONNALISES : null,
    options,
  );
  const roles = [
    ...(systeme.data?.roles ?? []),
    ...(personnalises.data?.roles ?? []),
  ];
  return {
    cle: "role",
    libelle: "Filtrer par rôle",
    options: [
      { libelle: "Propriétaire", valeur: "owner" },
      ...roles.map(({ code, name }) => ({ libelle: name, valeur: code })),
      { libelle: "Sans rôle", valeur: "none" },
    ],
  };
}

function RolesDuMembre({ is_owner, roles = [] }: Utilisateur) {
  if (!is_owner && roles.length === 0) {
    return <span className="text-texte-3">Aucun rôle</span>;
  }
  return (
    <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
      {is_owner ? (
        <Statut ton="info" icone={ShieldCheck} className="align-bottom">
          Propriétaire
        </Statut>
      ) : null}
      {roles.map(({ code, name, active, restricted }) => (
        <span key={code}>
          {name}
          {active && !restricted ? null : (
            <span className="text-texte-3">
              {active ? " (portée limitée)" : " (désactivé)"}
            </span>
          )}
        </span>
      ))}
    </span>
  );
}

const COLONNES: readonly Colonne<Utilisateur>[] = [
  {
    cle: "name",
    titre: "Utilisateur",
    triable: true,
    rendu: ({ email, display_name }) => (
      <IdentiteUtilisateur email={email} nom={display_name} />
    ),
  },
  {
    cle: "role",
    titre: "Rôle",
    rendu: (utilisateur) => <RolesDuMembre {...utilisateur} />,
  },
  {
    cle: "status",
    titre: "Statut",
    triable: true,
    rendu: ({ status }) => <StatutUtilisateurListe statut={status} />,
  },
  {
    cle: "last_login_at",
    titre: "Dernière connexion",
    alignement: "droite",
    triable: true,
    mobile: "precision",
    rendu: ({ last_login_at }) => (
      <span className="text-texte-2">
        {last_login_at ? momentLisible(last_login_at) : "Jamais"}
      </span>
    ),
  },
];

export function ListeUtilisateurs() {
  const liste = useListe<Utilisateur>(ROUTE_BFF_UTILISATEURS, {
    filtres: ["status", "role"],
  });
  const filtreRole = useFiltreRole();
  const refus = liste.lecture.error?.code;

  if (refus === "FORBIDDEN") {
    return (
      <>
        <EntetePage titre="Utilisateurs" />
        <AccesRefuse>
          Vous n&apos;avez pas la permission requise pour gérer les utilisateurs
          de cet établissement.
        </AccesRefuse>
      </>
    );
  }

  if (refus === "SESSION_INVALID") {
    return (
      <>
        <EntetePage titre="Utilisateurs" />
        <SessionExpiree>
          Connectez-vous à nouveau pour gérer les utilisateurs de votre
          établissement.
        </SessionExpiree>
      </>
    );
  }

  return (
    <>
      <EntetePage
        titre="Utilisateurs"
        // Largeur de lecture : la phrase passe à la ligne, l'action reste à droite.
        contexte={
          <span className="max-w-texte">
            Ouvrez la fiche d&apos;un membre pour lui attribuer ou retirer un
            rôle dans une portée donnée, avec effet immédiat.
          </span>
        }
        actions={
          <SiPermission code="user.create">
            <Button
              type="button"
              onClick={() =>
                naviguerVers("/administration/utilisateurs/inviter")
              }
            >
              <UserPlus aria-hidden="true" className="size-4.5" />
              Inviter un utilisateur
            </Button>
          </SiPermission>
        }
      />
      <div className="grid gap-x-12 gap-y-10 xl:grid-cols-[minmax(0,1fr)_18rem]">
        <TableauListe
          liste={liste}
          legende="Utilisateurs de l'établissement"
          entite={{ singulier: "membre", pluriel: "membres" }}
          recherche="Rechercher par nom ou e-mail…"
          className={SOUS_LE_NOM}
          filtres={[FILTRE_STATUT, filtreRole]}
          colonnes={COLONNES}
          cle={({ id }) => id}
          href={({ id }) => `/administration/utilisateurs/${id}`}
        />
        <Invitations />
      </div>
    </>
  );
}
