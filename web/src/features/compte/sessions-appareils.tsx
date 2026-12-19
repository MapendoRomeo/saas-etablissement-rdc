"use client";

import * as React from "react";
import { CircleAlert, CircleCheck } from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import {
  DataTable,
  type DataTableColumnDef,
} from "@/components/patterns/data-table";
import { ErrorState } from "@/components/patterns/error-state";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  chargerSession,
  type SessionCourante,
} from "@/lib/api/auth";
import {
  listerSessions,
  revoquerAutresSessions,
  revoquerSession,
  type SessionAppareil,
} from "@/lib/api/sessions";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";

/**
 * Sessions et appareils (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * Vérifie la session auprès du BFF puis affiche les sessions actives de
 * l'utilisateur connecté (date, appareil, agent, adresse IP, dernière
 * activité) dans un `DataTable` avec cartes sous 768 px. La révocation d'une
 * session ou de toutes les autres sessions demande confirmation, prend effet
 * immédiatement côté serveur et recharge la liste. Une session invalide ramène
 * à la connexion ; une panne propose « Réessayer ».
 */

type Etat =
  | { phase: "chargement" }
  | {
      phase: "liste";
      session: SessionCourante;
      sessions: SessionAppareil[];
    }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

type Dialogue =
  | { type: "aucun" }
  | { type: "unique"; session: SessionAppareil }
  | { type: "autres" };

type ResultatChargement =
  | { ok: true; session: SessionCourante; sessions: SessionAppareil[] }
  | { ok: false; expiree: boolean; requestId?: string };

async function chargerSessions(): Promise<ResultatChargement> {
  const session = await chargerSession();
  if (!session.ok) {
    return {
      ok: false,
      expiree: session.code === "SESSION_INVALID",
      requestId: session.requestId,
    };
  }
  const liste = await listerSessions();
  if (!liste.ok) {
    return {
      ok: false,
      expiree: liste.code === "SESSION_INVALID",
      requestId: liste.requestId,
    };
  }
  return { ok: true, session: session.donnees, sessions: liste.donnees };
}

function messageSuccesAutres(nombre: number): string {
  if (nombre === 0) return "Aucune autre session à révoquer.";
  if (nombre === 1) return "1 session révoquée. L'appareil devra se reconnecter.";
  return `${nombre} sessions révoquées. Ces appareils devront se reconnecter.`;
}

export function SessionsAppareils() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [dialogue, setDialogue] = React.useState<Dialogue>({ type: "aucun" });
  const [enAction, setEnAction] = React.useState(false);
  const [erreurDialogue, setErreurDialogue] = React.useState<string | undefined>(
    undefined,
  );
  const [succes, setSucces] = React.useState<string | null>(null);
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await chargerSessions();
    if (resultat.ok) {
      setEtat({
        phase: "liste",
        session: resultat.session,
        sessions: resultat.sessions,
      });
      return;
    }
    if (resultat.expiree) {
      setEtat({ phase: "expiree" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  const rafraichirListe = React.useCallback(async () => {
    const liste = await listerSessions();
    if (!liste.ok) {
      if (liste.code === "SESSION_INVALID") {
        setEtat({ phase: "expiree" });
        return;
      }
      setEtat({ phase: "panne", requestId: liste.requestId });
      return;
    }
    setEtat((precedent) =>
      precedent.phase === "liste"
        ? { ...precedent, sessions: liste.donnees }
        : precedent,
    );
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  function ouvrirDialogueUnique(session: SessionAppareil) {
    setErreurDialogue(undefined);
    setSucces(null);
    setDialogue({ type: "unique", session });
  }

  function ouvrirDialogueAutres() {
    setErreurDialogue(undefined);
    setSucces(null);
    setDialogue({ type: "autres" });
  }

  function fermerDialogue(ouvert: boolean) {
    if (!ouvert) {
      setDialogue({ type: "aucun" });
      setErreurDialogue(undefined);
    }
  }

  async function confirmerRevocation() {
    if (dialogue.type === "aucun" || enAction) return;
    setEnAction(true);
    setErreurDialogue(undefined);
    try {
      if (dialogue.type === "unique") {
        const resultat = await revoquerSession(dialogue.session.id);
        if (resultat.ok) {
          setDialogue({ type: "aucun" });
          setSucces("Session révoquée. L'appareil devra se reconnecter.");
          await rafraichirListe();
          return;
        }
        if (resultat.code === "SESSION_INVALID") {
          setDialogue({ type: "aucun" });
          setEtat({ phase: "expiree" });
          return;
        }
        setErreurDialogue(
          "La révocation n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.",
        );
        return;
      }

      const resultat = await revoquerAutresSessions();
      if (resultat.ok) {
        setDialogue({ type: "aucun" });
        setSucces(messageSuccesAutres(resultat.revokedCount));
        await rafraichirListe();
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        setDialogue({ type: "aucun" });
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurDialogue(
        "La révocation n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence à votre support.",
      );
    } finally {
      setEnAction(false);
    }
  }

  if (etat.phase === "chargement") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement de vos sessions…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement de vos sessions n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void charger();
        }}
      />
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
              Connectez-vous à nouveau pour gérer vos appareils.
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

  const { session, sessions } = etat;
  const autresSessions = sessions.filter((element) => !element.current);

  const colonnes: DataTableColumnDef<SessionAppareil>[] = [
    {
      accessorKey: "created_at",
      header: "Date",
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
      id: "tenant",
      accessorFn: (row) => row.tenant.tenant_name,
      header: "Établissement",
      cell: ({ row }) => (
        <span className="text-small text-neutral-950">
          {row.original.tenant.tenant_name}
        </span>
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
  ];

  const dialogueUnique =
    dialogue.type === "unique" ? dialogue.session : null;

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-col gap-1">
        <p className="text-caption text-neutral-700">
          Connecté en tant que{" "}
          <span className="font-medium">{session.email}</span>
        </p>
        <p className="text-small text-neutral-700">
          Établissement actuel :{" "}
          <span className="font-medium">{session.tenant.tenant_name}</span>
        </p>
      </div>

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
          variant="destructive"
          disabled={enAction || autresSessions.length === 0}
          onClick={ouvrirDialogueAutres}
        >
          Révoquer toutes les autres sessions
        </Button>
      </div>

      {succes ? (
        <p
          role="status"
          className="flex items-start gap-2 rounded-md border border-success-600 bg-success-bg px-3 py-2 text-small text-success-600"
        >
          <CircleCheck aria-hidden="true" className="mt-0.5 size-5 shrink-0" />
          <span>{succes}</span>
        </p>
      ) : null}

      <DataTable
        columns={colonnes}
        data={sessions}
        caption="Sessions et appareils"
        getRowId={(ligne) => ligne.id}
        getRowLabel={(ligne) =>
          `${ligne.device}${ligne.current ? " (session actuelle)" : ""}`
        }
        entityLabel="session"
        pageSize={10}
        searchable={false}
        emptyMessage="Aucune session active."
        rowActions={(ligne) =>
          ligne.current ? null : (
            <Button
              type="button"
              variant="destructive"
              size="sm"
              onClick={() => ouvrirDialogueUnique(ligne)}
            >
              Révoquer
            </Button>
          )
        }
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
                <dt className="font-medium text-neutral-950">Date :</dt>
                <dd>
                  le {formatDate(ligne.created_at)} à{" "}
                  {formatTime(ligne.created_at)}
                </dd>
              </div>
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">
                  Établissement :
                </dt>
                <dd>{ligne.tenant.tenant_name}</dd>
              </div>
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">Agent :</dt>
                <dd className="break-words">{ligne.agent ?? "—"}</dd>
              </div>
              <div className="flex flex-wrap gap-1">
                <dt className="font-medium text-neutral-950">Adresse IP :</dt>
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
            </dl>
            {ligne.current ? null : (
              <Button
                type="button"
                variant="destructive"
                size="sm"
                className="self-start"
                onClick={() => ouvrirDialogueUnique(ligne)}
              >
                Révoquer
              </Button>
            )}
          </div>
        )}
      />

      <ConfirmDialog
        open={dialogue.type === "unique"}
        onOpenChange={fermerDialogue}
        title="Révoquer cette session"
        description={
          dialogueUnique ? (
            <>
              <p>
                La session de l&apos;appareil « {dialogueUnique.device} »
                {dialogueUnique.ip_address
                  ? ` (${dialogueUnique.ip_address})`
                  : ""}{" "}
                sera révoquée immédiatement.
              </p>
              <p>Cet appareil devra se reconnecter pour accéder à son compte.</p>
            </>
          ) : (
            ""
          )
        }
        confirmLabel="Révoquer la session"
        loadingLabel="Révocation…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue}
        onConfirm={() => {
          void confirmerRevocation();
        }}
      />

      <ConfirmDialog
        open={dialogue.type === "autres"}
        onOpenChange={fermerDialogue}
        title="Révoquer toutes les autres sessions"
        description={
          <>
            <p>
              Toutes les autres sessions actives de votre compte seront
              révoquées immédiatement.
            </p>
            <p>Votre session actuelle reste active.</p>
          </>
        }
        confirmLabel="Révoquer les autres sessions"
        loadingLabel="Révocation…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue}
        onConfirm={() => {
          void confirmerRevocation();
        }}
      />
    </div>
  );
}
