"use client";

import * as React from "react";
import {
  Archive,
  CircleAlert,
  CircleCheck,
  CircleSlash,
  ShieldCheck,
} from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import {
  DataTable,
  type DataTableColumnDef,
} from "@/components/patterns/data-table";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  archiverUtilisateur,
  desactiverUtilisateur,
  lireUtilisateur,
  listerSessionsUtilisateur,
  revoquerSessionsUtilisateur,
  type SessionMembre,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { BadgeStatutUtilisateur } from "@/features/utilisateurs/badge-statut-utilisateur";
import {
  messageErreurUtilisateur,
  messageSessionsRevoquees,
} from "@/features/utilisateurs/messages-utilisateurs";

/**
 * Fiche d'un utilisateur de l'établissement (US-03-05, FR-IAM-011, FR-IAM-013,
 * FR-IAM-015, UX-IAM-03).
 *
 * En-tête : identité, statut et indicateur propriétaire. Onglets Rôles
 * (attribution fine livrée avec US-03-06), Sessions (sessions actives avec
 * révocation immédiate) et Audit (consultation détaillée à venir). Actions de
 * cycle de vie : désactivation avec confirmation simple, archivage logique
 * avec saisie exacte de l'adresse e-mail (l'historique et l'audit sont
 * conservés, aucune suppression physique). Les refus métier
 * (`LAST_ACTIVE_ADMIN`, `USER_STATE_INVALID`, `USER_NOT_FOUND`, `FORBIDDEN`)
 * sont traduits en français sans afficher le message brut du serveur.
 */

type Etat =
  | { phase: "chargement" }
  | {
      phase: "pret";
      utilisateur: Utilisateur;
      sessions: SessionMembre[];
    }
  | { phase: "expiree" }
  | { phase: "introuvable" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type Onglet = "roles" | "sessions" | "audit";
type Dialogue = "aucun" | "desactiver" | "archiver" | "sessions";

const ONGLETS: Array<{ id: Onglet; libelle: string }> = [
  { id: "roles", libelle: "Rôles" },
  { id: "sessions", libelle: "Sessions" },
  { id: "audit", libelle: "Audit" },
];

type ResultatChargement =
  | { ok: true; utilisateur: Utilisateur; sessions: SessionMembre[] }
  | {
      ok: false;
      expiree: boolean;
      introuvable: boolean;
      interdit: boolean;
      requestId?: string;
    };

function classerEchec(code: string, requestId?: string) {
  return {
    ok: false as const,
    expiree: code === "SESSION_INVALID",
    introuvable: code === "USER_NOT_FOUND",
    interdit: code === "FORBIDDEN",
    requestId,
  };
}

async function chargerFiche(userId: string): Promise<ResultatChargement> {
  const utilisateur = await lireUtilisateur(userId);
  if (!utilisateur.ok) return classerEchec(utilisateur.code, utilisateur.requestId);
  const sessions = await listerSessionsUtilisateur(userId);
  if (!sessions.ok) return classerEchec(sessions.code, sessions.requestId);
  return {
    ok: true,
    utilisateur: utilisateur.utilisateur,
    sessions: sessions.sessions,
  };
}

function messageSuccesTransition(
  transition: "desactiver" | "archiver",
  sessionsRevoked: number,
): string {
  if (transition === "desactiver") {
    return `Compte désactivé. ${messageSessionsRevoquees(sessionsRevoked)}`;
  }
  const suffixe =
    sessionsRevoked > 0 ? ` ${messageSessionsRevoquees(sessionsRevoked)}` : "";
  return `Compte archivé. L'historique et l'audit sont conservés.${suffixe}`;
}

export function FicheUtilisateur({ userId }: { userId: string }) {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [onglet, setOnglet] = React.useState<Onglet>("sessions");
  const [dialogue, setDialogue] = React.useState<Dialogue>("aucun");
  const [enAction, setEnAction] = React.useState(false);
  const [erreurDialogue, setErreurDialogue] = React.useState<string | null>(
    null,
  );
  const [succes, setSucces] = React.useState<string | null>(null);
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await chargerFiche(userId);
    if (resultat.ok) {
      setEtat({
        phase: "pret",
        utilisateur: resultat.utilisateur,
        sessions: resultat.sessions,
      });
      return;
    }
    if (resultat.expiree) {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultat.introuvable) {
      setEtat({ phase: "introuvable" });
      return;
    }
    if (resultat.interdit) {
      setEtat({ phase: "interdit" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, [userId]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  function ouvrirDialogue(type: Exclude<Dialogue, "aucun">) {
    setErreurDialogue(null);
    setSucces(null);
    setDialogue(type);
  }

  function fermerDialogue(ouvert: boolean) {
    if (!ouvert) {
      setDialogue("aucun");
      setErreurDialogue(null);
    }
  }

  async function confirmerTransition(transition: "desactiver" | "archiver") {
    if (enAction) return;
    setEnAction(true);
    setErreurDialogue(null);
    try {
      const resultat =
        transition === "desactiver"
          ? await desactiverUtilisateur(userId)
          : await archiverUtilisateur(userId);
      if (resultat.ok) {
        setDialogue("aucun");
        setSucces(messageSuccesTransition(transition, resultat.sessionsRevoked));
        setEtat((precedent) =>
          precedent.phase === "pret"
            ? {
                phase: "pret",
                utilisateur: resultat.utilisateur,
                sessions: [],
              }
            : precedent,
        );
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        setDialogue("aucun");
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurDialogue(messageErreurUtilisateur(resultat.code));
    } finally {
      setEnAction(false);
    }
  }

  async function confirmerRevocationSessions() {
    if (enAction) return;
    setEnAction(true);
    setErreurDialogue(null);
    try {
      const resultat = await revoquerSessionsUtilisateur(userId);
      if (resultat.ok) {
        setDialogue("aucun");
        setSucces(`Sessions révoquées. ${messageSessionsRevoquees(resultat.sessionsRevoked)}`);
        const sessions = await listerSessionsUtilisateur(userId);
        if (sessions.ok) {
          setEtat((precedent) =>
            precedent.phase === "pret"
              ? { ...precedent, sessions: sessions.sessions }
              : precedent,
          );
        } else if (sessions.code === "SESSION_INVALID") {
          setEtat({ phase: "expiree" });
        }
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        setDialogue("aucun");
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurDialogue(messageErreurUtilisateur(resultat.code));
    } finally {
      setEnAction(false);
    }
  }

  if (etat.phase === "chargement") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement de la fiche utilisateur…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement de la fiche utilisateur n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void charger();
        }}
      />
    );
  }

  if (etat.phase === "introuvable") {
    return (
      <div className="flex flex-col gap-4">
        <EmptyState
          title="Utilisateur introuvable"
          description="Cet utilisateur est introuvable dans cet établissement."
        />
        <Button
          type="button"
          variant="secondary"
          onClick={() => naviguerVers("/administration/utilisateurs")}
        >
          Retour à la liste des utilisateurs
        </Button>
      </div>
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
            Vous n&apos;avez pas la permission requise pour consulter les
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
              Connectez-vous à nouveau pour consulter cet utilisateur.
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

  const { utilisateur, sessions } = etat;
  const desactivationPossible =
    utilisateur.status !== "suspended" && utilisateur.status !== "archived";
  const archivagePossible = utilisateur.status !== "archived";

  const colonnesSessions: DataTableColumnDef<SessionMembre>[] = [
    {
      accessorKey: "device",
      header: "Appareil",
      cell: ({ row }) => (
        <div className="flex flex-col items-start gap-1">
          <span className="text-small font-medium text-neutral-950">
            {row.original.device}
          </span>
          {row.original.current ? (
            <StatusBadge tone="info" icon={CircleCheck}>
              Session actuelle
            </StatusBadge>
          ) : null}
        </div>
      ),
    },
    {
      id: "agent",
      accessorFn: (row) => row.agent ?? "—",
      header: "Agent",
      cell: ({ row }) => (
        <span className="block max-w-xs break-words text-caption text-neutral-700">
          {row.original.agent ?? "—"}
        </span>
      ),
    },
    {
      id: "ip",
      accessorFn: (row) => row.ip_address ?? "—",
      header: "Adresse IP",
      cell: ({ row }) => (
        <span className="text-small text-neutral-950">
          {row.original.ip_address ?? "—"}
        </span>
      ),
    },
    {
      accessorKey: "created_at",
      header: "Créée le",
      cell: ({ row }) => (
        <div className="flex flex-col">
          <span className="text-small text-neutral-950">
            {formatDate(row.original.created_at)}
          </span>
          <span className="text-caption text-neutral-700">
            {formatTime(row.original.created_at)}
          </span>
        </div>
      ),
    },
    {
      accessorKey: "last_activity_at",
      header: "Dernière activité",
      cell: ({ row }) => (
        <div className="flex flex-col">
          <span className="text-small text-neutral-950">
            {formatDate(row.original.last_activity_at)}
          </span>
          <span className="text-caption text-neutral-700">
            {formatTime(row.original.last_activity_at)}
          </span>
        </div>
      ),
    },
    {
      accessorKey: "expires_at",
      header: "Expire le",
      cell: ({ row }) => (
        <div className="flex flex-col">
          <span className="text-small text-neutral-950">
            {formatDate(row.original.expires_at)}
          </span>
          <span className="text-caption text-neutral-700">
            {formatTime(row.original.expires_at)}
          </span>
        </div>
      ),
    },
  ];

  return (
    <div className="flex flex-col gap-5">
      <header className="flex flex-col gap-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-title font-semibold break-words text-neutral-950">
                {utilisateur.email}
              </h2>
              <BadgeStatutUtilisateur statut={utilisateur.status} />
              {utilisateur.is_owner ? (
                <StatusBadge tone="info" icon={ShieldCheck}>
                  Propriétaire
                </StatusBadge>
              ) : null}
            </div>
            <dl className="flex flex-wrap gap-x-6 gap-y-1 text-caption text-neutral-700">
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">
                  Membre depuis :
                </dt>
                <dd>
                  {utilisateur.joined_at
                    ? `le ${formatDate(utilisateur.joined_at)}`
                    : "—"}
                </dd>
              </div>
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">
                  Dernière connexion :
                </dt>
                <dd>
                  {utilisateur.last_login_at
                    ? `le ${formatDate(utilisateur.last_login_at)} à ${formatTime(utilisateur.last_login_at)}`
                    : "Jamais"}
                </dd>
              </div>
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">Créé le :</dt>
                <dd>
                  le {formatDate(utilisateur.created_at)} à{" "}
                  {formatTime(utilisateur.created_at)}
                </dd>
              </div>
            </dl>
          </div>
          <Button
            type="button"
            variant="secondary"
            onClick={() => naviguerVers("/administration/utilisateurs")}
          >
            Retour à la liste
          </Button>
        </div>

        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="destructive"
            disabled={enAction || !desactivationPossible}
            onClick={() => ouvrirDialogue("desactiver")}
          >
            <CircleSlash aria-hidden="true" className="size-4" />
            Désactiver le compte
          </Button>
          <Button
            type="button"
            variant="destructive"
            disabled={enAction || !archivagePossible}
            onClick={() => ouvrirDialogue("archiver")}
          >
            <Archive aria-hidden="true" className="size-4" />
            Archiver le compte
          </Button>
        </div>
      </header>

      {succes ? (
        <p
          role="status"
          className="flex items-start gap-2 rounded-md border border-success-600 bg-success-bg px-3 py-2 text-small text-success-600"
        >
          <CircleCheck aria-hidden="true" className="mt-0.5 size-5 shrink-0" />
          <span>{succes}</span>
        </p>
      ) : null}

      <div
        role="tablist"
        aria-label="Détails de l'utilisateur"
        className="flex flex-wrap gap-1 border-b border-neutral-200"
      >
        {ONGLETS.map((element) => {
          const actif = onglet === element.id;
          return (
            <button
              key={element.id}
              type="button"
              role="tab"
              id={`onglet-${element.id}`}
              aria-selected={actif}
              aria-controls={`panneau-${element.id}`}
              onClick={() => setOnglet(element.id)}
              className={
                actif
                  ? "-mb-px rounded-t-sm border-b-2 border-brand-700 px-3 py-2 text-small font-medium text-brand-700 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus"
                  : "-mb-px rounded-t-sm border-b-2 border-transparent px-3 py-2 text-small font-medium text-neutral-700 transition-colors hover:text-brand-700 focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus"
              }
            >
              {element.libelle}
            </button>
          );
        })}
      </div>

      {onglet === "roles" ? (
        <section
          role="tabpanel"
          id="panneau-roles"
          aria-labelledby="onglet-roles"
          className="flex flex-col gap-2 text-small text-neutral-700"
        >
          {utilisateur.is_owner ? (
            <p>
              Ce membre est{" "}
              <span className="font-medium text-neutral-950">propriétaire</span>{" "}
              de l&apos;établissement : il détient l&apos;ensemble des
              permissions.
            </p>
          ) : (
            <p>
              Ce membre ne détient aucun rôle attribué à ce stade.
            </p>
          )}
          <p>
            L&apos;attribution et le retrait des rôles avec effet immédiat
            seront disponibles avec l&apos;écran de gestion des rôles des
            membres (US-03-06).
          </p>
        </section>
      ) : null}

      {onglet === "sessions" ? (
        <section
          role="tabpanel"
          id="panneau-sessions"
          aria-labelledby="onglet-sessions"
          className="flex flex-col gap-4"
        >
          {sessions.length === 0 ? (
            <EmptyState
              title="Aucune session active"
              description="Ce membre n'a aucune session active dans cet établissement."
            />
          ) : (
            <DataTable
              columns={colonnesSessions}
              data={sessions}
              caption="Sessions actives du membre"
              getRowId={(ligne) => ligne.id}
              getRowLabel={(ligne) =>
                `${ligne.device}${ligne.current ? " (session actuelle)" : ""}`
              }
              entityLabel="session"
              pageSize={10}
              searchable={false}
              emptyMessage="Aucune session active."
              renderMobileCard={(ligne) => (
                <div className="flex flex-col gap-2">
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <span className="text-small font-semibold text-neutral-950">
                      {ligne.device}
                    </span>
                    {ligne.current ? (
                      <StatusBadge tone="info" icon={CircleCheck}>
                        Session actuelle
                      </StatusBadge>
                    ) : null}
                  </div>
                  <dl className="flex flex-col gap-1 text-caption text-neutral-700">
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">Agent :</dt>
                      <dd className="break-words">{ligne.agent ?? "—"}</dd>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">
                        Adresse IP :
                      </dt>
                      <dd>{ligne.ip_address ?? "—"}</dd>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">
                        Dernière activité :
                      </dt>
                      <dd>
                        le {formatDate(ligne.last_activity_at)} à{" "}
                        {formatTime(ligne.last_activity_at)}
                      </dd>
                    </div>
                    <div className="flex flex-wrap gap-1">
                      <dt className="font-medium text-neutral-950">
                        Expire le :
                      </dt>
                      <dd>
                        le {formatDate(ligne.expires_at)} à{" "}
                        {formatTime(ligne.expires_at)}
                      </dd>
                    </div>
                  </dl>
                </div>
              )}
            />
          )}
          <div>
            <Button
              type="button"
              variant="destructive"
              disabled={enAction || sessions.length === 0}
              onClick={() => ouvrirDialogue("sessions")}
            >
              Révoquer toutes les sessions
            </Button>
          </div>
        </section>
      ) : null}

      {onglet === "audit" ? (
        <section
          role="tabpanel"
          id="panneau-audit"
          aria-labelledby="onglet-audit"
          className="flex flex-col gap-2 text-small text-neutral-700"
        >
          <p>
            Les actions de gestion de ce compte (invitation, révocation de
            sessions, désactivation, archivage) sont enregistrées dans le
            journal d&apos;audit avec l&apos;adresse e-mail masquée, sans aucun
            jeton.
          </p>
          <p>
            L&apos;écran de consultation détaillée du journal d&apos;audit sera
            livré ultérieurement.
          </p>
        </section>
      ) : null}

      <ConfirmDialog
        open={dialogue === "desactiver"}
        onOpenChange={fermerDialogue}
        title="Désactiver ce compte"
        description={
          <>
            <p>
              Le membre <span className="font-medium">{utilisateur.email}</span>{" "}
              sera désactivé immédiatement : toutes ses sessions actives seront
              révoquées et il ne pourra plus accéder à l&apos;établissement.
            </p>
            <p>
              Son historique et le journal d&apos;audit sont conservés.
            </p>
          </>
        }
        confirmLabel="Désactiver le compte"
        loadingLabel="Désactivation…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerTransition("desactiver");
        }}
      />

      <ConfirmDialog
        open={dialogue === "archiver"}
        onOpenChange={fermerDialogue}
        title="Archiver ce compte"
        description={
          <>
            <p>
              Le membre <span className="font-medium">{utilisateur.email}</span>{" "}
              sera archivé immédiatement : son accès est retiré et ses sessions
              actives sont révoquées.
            </p>
            <p>
              Sa fiche, son historique et le journal d&apos;audit sont
              conservés (aucune suppression physique). Un compte archivé ne
              peut plus être réactivé.
            </p>
          </>
        }
        confirmLabel="Archiver le compte"
        loadingLabel="Archivage…"
        variant="destructive"
        confirmationText={utilisateur.email}
        confirmationPlaceholder="Adresse e-mail du compte"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerTransition("archiver");
        }}
      />

      <ConfirmDialog
        open={dialogue === "sessions"}
        onOpenChange={fermerDialogue}
        title="Révoquer toutes les sessions"
        description={
          <>
            <p>
              Toutes les sessions actives de{" "}
              <span className="font-medium">{utilisateur.email}</span> dans cet
              établissement seront révoquées immédiatement.
            </p>
            <p>L&apos;utilisateur devra se reconnecter pour accéder à son compte.</p>
          </>
        }
        confirmLabel="Révoquer les sessions"
        loadingLabel="Révocation…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerRevocationSessions();
        }}
      />
    </div>
  );
}
