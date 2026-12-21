"use client";

import * as React from "react";
import { CircleAlert, Clock, ShieldCheck, UserPlus, Users } from "lucide-react";
import {
  DataTable,
  type DataTableColumnDef,
  type DataTableFilter,
} from "@/components/patterns/data-table";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  listerUtilisateurs,
  type InvitationEnAttente,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { BadgeStatutUtilisateur } from "@/features/utilisateurs/badge-statut-utilisateur";

/**
 * Liste des utilisateurs de l'établissement (US-03-05, FR-IAM-001, FR-IAM-011,
 * UX-IAM-01).
 *
 * Affiche les membres (identité, rôle propriétaire ou membre, statut, dernière
 * connexion) dans un `DataTable` filtrable par statut et rôle, avec cartes
 * sous 768 px, ainsi que les invitations en attente (jamais de jeton exposé).
 * Actions : inviter un utilisateur et ouvrir sa fiche (où rôles et portées se
 * gèrent avec effet immédiat, US-03-06). Une session invalide ramène à la
 * connexion ; un manque de permission et une panne sont expliqués sans message
 * brut serveur.
 */

type Etat =
  | { phase: "chargement" }
  | {
      phase: "liste";
      utilisateurs: Utilisateur[];
      invitations: InvitationEnAttente[];
    }
  | { phase: "expiree" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

const FILTRES: DataTableFilter[] = [
  {
    id: "status",
    label: "Filtrer par statut",
    options: [
      { label: "Actif", value: "active" },
      { label: "Invité", value: "invited" },
      { label: "Désactivé", value: "suspended" },
      { label: "Archivé", value: "archived" },
    ],
  },
  {
    id: "role",
    label: "Filtrer par rôle",
    options: [
      { label: "Propriétaire", value: "owner" },
      { label: "Membre", value: "member" },
    ],
  },
];

function libelleDerniereConnexion(utilisateur: Utilisateur): string {
  if (!utilisateur.last_login_at) return "Jamais";
  return `le ${formatDate(utilisateur.last_login_at)} à ${formatTime(utilisateur.last_login_at)}`;
}

function BlocRole({ utilisateur }: { utilisateur: Utilisateur }) {
  if (utilisateur.is_owner) {
    return (
      <StatusBadge tone="info" icon={ShieldCheck}>
        Propriétaire
      </StatusBadge>
    );
  }
  return <span className="text-small text-neutral-700">Membre</span>;
}

export function ListeUtilisateurs() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await listerUtilisateurs();
    if (resultat.ok) {
      setEtat({
        phase: "liste",
        utilisateurs: resultat.utilisateurs,
        invitations: resultat.invitations,
      });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultat.code === "FORBIDDEN") {
      setEtat({ phase: "interdit" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  if (etat.phase === "chargement") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement des utilisateurs…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement des utilisateurs n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void charger();
        }}
      />
    );
  }

  if (etat.phase === "interdit") {
    return (
      <div
        role="alert"
        data-slot="acces-refuse"
        className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
      >
        <CircleAlert
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-danger-600"
        />
        <div className="flex flex-1 flex-col gap-1">
          <p className="text-small font-semibold text-neutral-950">
            Accès non autorisé
          </p>
          <p className="text-small text-neutral-700">
            Vous n&apos;avez pas la permission requise pour gérer les
            utilisateurs de cet établissement.
          </p>
        </div>
      </div>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="session-expiree"
          className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              Votre session n&apos;est pas valide.
            </p>
            <p className="text-small text-neutral-700">
              Connectez-vous à nouveau pour gérer les utilisateurs de votre
              établissement.
            </p>
          </div>
        </div>
        <Button
          type="button"
          className="w-full"
          onClick={() => naviguerVers("/connexion")}
        >
          Se connecter
        </Button>
      </div>
    );
  }

  const { utilisateurs, invitations } = etat;

  const colonnes: DataTableColumnDef<Utilisateur>[] = [
    {
      accessorKey: "email",
      header: "Utilisateur",
      cell: ({ row }) => (
        <div className="flex flex-col items-start gap-1">
          <span className="text-small font-medium text-neutral-950">
            {row.original.email}
          </span>
          {row.original.is_owner ? (
            <StatusBadge tone="info" icon={ShieldCheck}>
              Propriétaire
            </StatusBadge>
          ) : null}
        </div>
      ),
    },
    {
      id: "role",
      accessorFn: (row) => (row.is_owner ? "owner" : "member"),
      header: "Rôle",
      cell: ({ row }) => <BlocRole utilisateur={row.original} />,
    },
    {
      accessorKey: "status",
      header: "Statut",
      cell: ({ row }) => (
        <BadgeStatutUtilisateur statut={row.original.status} />
      ),
    },
    {
      accessorKey: "last_login_at",
      header: "Dernière connexion",
      cell: ({ row }) => (
        <span className="text-small text-neutral-700">
          {libelleDerniereConnexion(row.original)}
        </span>
      ),
    },
  ];

  const messageMembres =
    utilisateurs.length > 1
      ? `${utilisateurs.length} membres dans l'établissement`
      : `${utilisateurs.length} membre dans l'établissement`;

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Button
          type="button"
          variant="secondary"
          onClick={() => naviguerVers("/espace")}
        >
          Retour à mon espace
        </Button>
        <Button
          type="button"
          onClick={() => naviguerVers("/administration/utilisateurs/inviter")}
        >
          <UserPlus aria-hidden="true" className="size-4" />
          Inviter un utilisateur
        </Button>
      </div>

      <p className="text-small text-neutral-700">
        {messageMembres}. Ouvrez la fiche d&apos;un membre pour lui attribuer ou
        retirer un rôle dans une portée donnée, avec effet immédiat.
      </p>

      <DataTable
        columns={colonnes}
        data={utilisateurs}
        caption="Utilisateurs de l'établissement"
        getRowId={(ligne) => ligne.id}
        getRowLabel={(ligne) => ligne.email}
        entityLabel="utilisateur"
        pageSize={20}
        filters={FILTRES}
        searchPlaceholder="Rechercher par e-mail…"
        emptyMessage="Aucun utilisateur ne correspond aux critères."
        rowActions={(ligne) => (
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() =>
              naviguerVers(`/administration/utilisateurs/${ligne.id}`)
            }
          >
            Ouvrir la fiche
          </Button>
        )}
        renderMobileCard={(ligne) => (
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <span className="text-small font-semibold break-words text-neutral-950">
                {ligne.email}
              </span>
              <BadgeStatutUtilisateur statut={ligne.status} />
            </div>
            <dl className="flex flex-col gap-1 text-caption text-neutral-700">
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">Rôle :</dt>
                <dd>
                  {ligne.is_owner ? "Propriétaire" : "Membre"}
                </dd>
              </div>
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">
                  Dernière connexion :
                </dt>
                <dd>{libelleDerniereConnexion(ligne)}</dd>
              </div>
            </dl>
            <Button
              type="button"
              variant="secondary"
              size="sm"
              className="self-start"
              onClick={() =>
                naviguerVers(`/administration/utilisateurs/${ligne.id}`)
              }
            >
              Ouvrir la fiche
            </Button>
          </div>
        )}
      />

      <section
        aria-labelledby="invitations-en-attente-titre"
        className="flex flex-col gap-3"
      >
        <h2
          id="invitations-en-attente-titre"
          className="text-body font-semibold text-neutral-950"
        >
          Invitations en attente ({invitations.length})
        </h2>
        <p className="text-caption text-neutral-700">
          Le lien d&apos;activation est transmis uniquement par e-mail : aucun
          jeton n&apos;est affiché ici.
        </p>
        {invitations.length === 0 ? (
          <EmptyState
            icon={Users}
            title="Aucune invitation en attente"
            description="Toutes les invitations émises ont été acceptées, révoquées ou ont expiré."
          />
        ) : (
          <ul className="flex flex-col gap-3">
            {invitations.map((invitation) => (
              <li key={invitation.id}>
                <article className="flex flex-col gap-2 rounded-md border border-neutral-200 bg-surface p-4">
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <span className="text-small font-medium break-words text-neutral-950">
                      {invitation.email}
                    </span>
                    <StatusBadge tone="warning" icon={Clock}>
                      En attente
                    </StatusBadge>
                  </div>
                  <dl className="flex flex-col gap-1 text-caption text-neutral-700">
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">Rôle :</dt>
                      <dd>
                        <code>{invitation.role_code}</code>
                      </dd>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">
                        Expire :
                      </dt>
                      <dd>
                        le {formatDate(invitation.expires_at)} à{" "}
                        {formatTime(invitation.expires_at)}
                      </dd>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">
                        Envoyée :
                      </dt>
                      <dd>
                        le {formatDate(invitation.created_at)} à{" "}
                        {formatTime(invitation.created_at)}
                      </dd>
                    </div>
                  </dl>
                </article>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
