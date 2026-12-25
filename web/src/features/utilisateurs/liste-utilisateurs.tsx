"use client";

import * as React from "react";
import { ShieldCheck, UserPlus } from "lucide-react";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  TableauListe,
  useListe,
  type FiltreListe,
} from "@/components/patterns/liste";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import type { Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import {
  ROUTE_BFF_INVITATIONS,
  ROUTE_BFF_UTILISATEURS,
  type InvitationEnAttente,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import { naviguerVers } from "@/lib/navigation";
import { SiPermission } from "@/lib/session/session";
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { momentEnPhrase, momentLisible } from "@/features/compte/moments";
import { Pagination } from "@/features/compte/pagination";
import { StatutUtilisateurListe } from "@/features/utilisateurs/badge-statut-utilisateur";
import { IdentiteUtilisateur } from "@/features/utilisateurs/identite-utilisateur";

/**
 * Liste des utilisateurs de l'établissement (US-03-05, FR-IAM-001, FR-IAM-011,
 * UX-IAM-01).
 *
 * Les membres (nom, adresse, propriétaire ou membre, statut, dernière connexion)
 * se cherchent, se filtrent et se trient sur le serveur, page par page ; toute
 * la ligne mène à la fiche, où rôles et portées se gèrent avec effet immédiat
 * (US-03-06). Les invitations en attente tiennent à côté, avec leurs propres
 * pages, sans jamais montrer de jeton. Une session invalide ramène à la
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

const FILTRE_ROLE: FiltreListe = {
  cle: "role",
  libelle: "Filtrer par rôle",
  options: [
    { libelle: "Propriétaire", valeur: "owner" },
    { libelle: "Membre", valeur: "member" },
  ],
};

const INVITATIONS_PAR_PAGE = 20;

/** L'API ne donne que le code du rôle ; ceux-ci ont un accent ou un article. */
const NOMS_ROLES: Record<string, string> = {
  BIBLIOTHECAIRE: "Bibliothécaire",
  DIRECTEUR_DISCIPLINES: "Directeur des disciplines",
  DIRECTEUR_ETUDES: "Directeur des études",
  ELEVE: "Élève",
  PREFET_ETUDES: "Préfet des études",
};

function RoleInvite({ code }: { code: string }) {
  return (
    <span className="font-medium text-texte-1 lowercase first-letter:uppercase">
      {NOMS_ROLES[code] ?? code.replaceAll("_", " ")}
    </span>
  );
}

const COLONNES: readonly Colonne<Utilisateur>[] = [
  {
    cle: "email",
    titre: "Utilisateur",
    triable: true,
    rendu: ({ email, display_name }) => (
      <IdentiteUtilisateur email={email} nom={display_name} />
    ),
  },
  {
    cle: "role",
    titre: "Rôle",
    rendu: ({ is_owner }) =>
      is_owner ? (
        <Statut ton="info" icone={ShieldCheck} className="align-bottom">
          Propriétaire
        </Statut>
      ) : (
        <Statut>Membre</Statut>
      ),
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

function Invitations() {
  const [page, setPage] = React.useState(1);
  const lecture = useLecture<PageApi<InvitationEnAttente>>(
    ROUTE_BFF_INVITATIONS,
    {
      parametres: { page, page_size: INVITATIONS_PAR_PAGE },
      garderPrecedent: true,
    },
  );
  return (
    <section
      aria-labelledby="invitations-en-attente-titre"
      className="flex flex-col gap-3"
    >
      <h2
        id="invitations-en-attente-titre"
        className="text-title font-semibold"
      >
        Invitations en attente{lecture.data ? ` (${lecture.data.total})` : ""}
      </h2>
      <EtatLecture
        lecture={lecture}
        titreErreur="Les invitations n'ont pas pu être chargées."
        chargement={<SkeletonTable rows={3} columns={1} />}
        estVide={({ total }) => total === 0}
        vide={
          <div className="flex flex-col gap-1 text-small">
            <p className="font-semibold">Aucune invitation en attente</p>
            <p className="text-texte-2">
              Toutes les invitations émises ont été acceptées, révoquées ou ont
              expiré.
            </p>
          </div>
        }
      >
        {({ items, total }) => (
          <>
            <ul className="flex flex-col gap-4">
              {items.map((invitation) => (
                <li key={invitation.id} className="text-small">
                  <IdentiteUtilisateur email={invitation.email} attendue>
                    <span className="flex flex-wrap gap-x-1.5 text-caption font-normal text-texte-2">
                      <RoleInvite code={invitation.role_code} />
                      <span>
                        · expire {momentEnPhrase(invitation.expires_at)}
                      </span>
                    </span>
                  </IdentiteUtilisateur>
                </li>
              ))}
            </ul>
            <Pagination
              libelle="Pagination des invitations"
              page={page}
              pages={Math.ceil(total / INVITATIONS_PAR_PAGE)}
              surPage={setPage}
            />
          </>
        )}
      </EtatLecture>
      <p className="text-caption text-texte-2">
        Le lien d&apos;activation est transmis uniquement par e-mail : aucun
        jeton n&apos;est affiché ici.
      </p>
    </section>
  );
}

export function ListeUtilisateurs() {
  const liste = useListe<Utilisateur>(ROUTE_BFF_UTILISATEURS, {
    filtres: ["status", "role"],
  });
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
          filtres={[FILTRE_STATUT, FILTRE_ROLE]}
          colonnes={COLONNES}
          cle={({ id }) => id}
          href={({ id }) => `/administration/utilisateurs/${id}`}
        />
        <Invitations />
      </div>
    </>
  );
}
