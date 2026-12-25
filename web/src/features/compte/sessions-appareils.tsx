"use client";

import * as React from "react";
import { MonitorSmartphone } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { EntetePage, SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { SessionExpiree } from "@/features/compte/etats-acces";
import { TableauAppareils } from "@/features/compte/tableau-appareils";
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

/**
 * Sessions et appareils (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * Vérifie la session auprès du BFF puis affiche une ligne par appareil où le
 * compte est ouvert, celui qu'on a en main en premier. La révocation d'une
 * session ou de toutes les autres demande confirmation, prend effet
 * immédiatement côté serveur et recharge la liste. Une session invalide ramène
 * à la connexion ; une panne propose « Réessayer ». `integre` en fait une
 * section de « Mon compte » au lieu d'un écran.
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

export function SessionsAppareils({ integre = false }: { integre?: boolean }) {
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

  const liste = etat.phase === "liste" ? etat : null;
  const autres = liste?.sessions.filter(({ current }) => !current).length ?? 0;
  const dialogueUnique =
    dialogue.type === "unique" ? dialogue.session : null;

  const revoquerTout = liste ? (
    <Button
      type="button"
      variant="secondary"
      disabled={enAction || autres === 0}
      onClick={ouvrirDialogueAutres}
    >
      Révoquer toutes les autres sessions
    </Button>
  ) : null;

  const contenu = (
    <>
      {etat.phase === "chargement" ? (
        <SkeletonTable rows={3} label="Chargement de vos sessions…" />
      ) : null}

      {etat.phase === "panne" ? (
        <ErrorState
          description="Le chargement de vos sessions n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void charger();
          }}
        />
      ) : null}

      {etat.phase === "expiree" ? (
        <SessionExpiree>
          Connectez-vous à nouveau pour gérer vos appareils.
        </SessionExpiree>
      ) : null}

      {succes ? <Alerte ton="succes" titre={succes} /> : null}

      {liste && liste.sessions.length === 0 ? (
        <EmptyState icon={MonitorSmartphone} title="Aucune session active." />
      ) : null}

      {liste && liste.sessions.length > 0 ? (
        <TableauAppareils
          legende="Sessions et appareils"
          appareils={liste.sessions}
          actions={(appareil) =>
            appareil.current ? null : (
              <Button
                type="button"
                variant="danger"
                size="sm"
                onClick={() => ouvrirDialogueUnique(appareil)}
              >
                Révoquer
              </Button>
            )
          }
        />
      ) : null}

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
    </>
  );

  if (integre) {
    return (
      <SectionPage
        titre="Appareils connectés"
        aide="Révoquez l'accès d'un appareil que vous ne reconnaissez pas."
        actions={revoquerTout}
      >
        {contenu}
      </SectionPage>
    );
  }

  return (
    <>
      <EntetePage
        titre="Sessions et appareils"
        precision={liste?.sessions.length}
        contexte={
          liste
            ? [
                <span key="compte">
                  Connecté en tant que{" "}
                  <span className="font-semibold text-texte-1">
                    {liste.session.email}
                  </span>
                </span>,
                <span key="ecole">
                  Établissement actuel :{" "}
                  <span className="font-semibold text-texte-1">
                    {liste.session.tenant.tenant_name}
                  </span>
                </span>,
              ]
            : undefined
        }
        actions={revoquerTout}
      />
      {contenu}
    </>
  );
}
