"use client";

import * as React from "react";
import { CircleAlert } from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import {
  chargerSession,
  deconnecter,
  selectionnerEtablissement,
  type AppartenanceActive,
  type SessionCourante,
} from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import {
  effacerSelection,
  lireSelection,
  type SelectionEnAttente,
} from "@/lib/auth/selection";
import { naviguerVers } from "@/lib/navigation";
import { cn } from "@/lib/utils";

/**
 * Choix et bascule d'établissement (US-02-04, UX-AUTH-02, UC-AUTH-005).
 *
 * Deux modes :
 * - sélection (plusieurs appartenances, ticket court en `sessionStorage`) :
 *   la carte choisie est échangée via le BFF contre une session scopée sur le
 *   tenant, l'appartenance étant revérifiée côté serveur ;
 * - bascule (session déjà ouverte) : la session courante est lue côté serveur,
 *   le changement exige une confirmation explicite, l'ancienne session est
 *   révoquée par l'API puis la nouvelle est ouverte.
 *
 * Avant chaque navigation pleine page, les caches locaux sont purgés : aucune
 * donnée de l'ancien établissement ne subsiste en mémoire. Un tenant non
 * autorisé est refusé (403) sans quitter l'écran ; un ticket expiré ou une
 * session invalide ramène à la connexion.
 */

type EtatExpiree = {
  titre: string;
  description: string;
};

type Etat =
  | { phase: "initialisation" }
  | { phase: "selection"; selection: SelectionEnAttente }
  | { phase: "bascule"; session: SessionCourante }
  | { phase: "expiree"; issue: EtatExpiree }
  | { phase: "panne"; requestId?: string };

const ISSUE_SELECTION_EXPIREE: EtatExpiree = {
  titre: "Votre sélection a expiré.",
  description:
    "Reconnectez-vous pour choisir à nouveau l'établissement dans lequel travailler.",
};

const ISSUE_SESSION_INVALIDE: EtatExpiree = {
  titre: "Votre session n'est pas valide.",
  description:
    "Connectez-vous à nouveau pour choisir l'établissement dans lequel travailler.",
};

const MESSAGE_NON_AUTORISE =
  "Vous n'êtes pas autorisé à accéder à cet établissement.";

type PanneAction = {
  appartenance: AppartenanceActive;
  requestId?: string;
};

function BanniereErreur({ titre }: { titre: string }) {
  return (
    <div
      role="alert"
      data-slot="erreur-selection"
      className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
    >
      <CircleAlert
        aria-hidden="true"
        className="mt-0.5 size-5 shrink-0 text-danger-600"
      />
      <div className="flex flex-1 flex-col gap-1">
        <p className="text-small font-semibold text-neutral-950">{titre}</p>
      </div>
    </div>
  );
}

type CarteEtablissementProps = {
  appartenance: AppartenanceActive;
  courant?: boolean;
  enCours?: boolean;
  desactive: boolean;
  libelleAction: string;
  onChoisir: () => void;
};

function CarteEtablissement({
  appartenance,
  courant = false,
  enCours = false,
  desactive,
  libelleAction,
  onChoisir,
}: CarteEtablissementProps) {
  return (
    <li>
      <button
        type="button"
        data-slot="carte-etablissement"
        aria-current={courant ? "true" : undefined}
        aria-busy={enCours || undefined}
        disabled={courant || desactive || enCours}
        onClick={onChoisir}
        className={cn(
          "flex w-full flex-col gap-1 rounded-md border px-4 py-4 text-left transition-colors",
          "focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus",
          "disabled:cursor-not-allowed disabled:opacity-60",
          courant
            ? "border-brand-700 bg-brand-50"
            : "border-neutral-200 bg-surface hover:border-brand-600 hover:bg-neutral-50",
        )}
      >
        <span className="flex flex-wrap items-center gap-2">
          <span className="text-body font-semibold text-neutral-950">
            {appartenance.tenant_name}
          </span>
          {courant ? (
            <span className="rounded-sm border border-brand-700 bg-surface px-2 py-0.5 text-caption font-medium text-brand-700">
              Établissement actuel
            </span>
          ) : null}
        </span>
        <span className="text-small text-neutral-700">
          {enCours ? "Ouverture en cours…" : libelleAction}
        </span>
      </button>
    </li>
  );
}

export function EtablissementSelector() {
  // Le rendu initial est identique côté serveur et client ; la sélection
  // courte en sessionStorage (si valide et non expirée) détermine le mode
  // après le montage, sinon la session courante est vérifiée.
  const [etat, setEtat] = React.useState<Etat>({ phase: "initialisation" });
  const [cibleEnCours, setCibleEnCours] = React.useState<string | null>(null);
  const [enDeconnexion, setEnDeconnexion] = React.useState(false);
  const [alerte, setAlerte] = React.useState<string | null>(null);
  const [panneAction, setPanneAction] = React.useState<PanneAction | null>(
    null,
  );
  const [dialogueCible, setDialogueCible] =
    React.useState<AppartenanceActive | null>(null);
  const lanceRef = React.useRef(false);

  const verifierSession = React.useCallback(async () => {
    setEtat({ phase: "initialisation" });
    setAlerte(null);
    setPanneAction(null);

    const resultat = await chargerSession();
    if (resultat.ok) {
      setEtat({ phase: "bascule", session: resultat.donnees });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree", issue: ISSUE_SESSION_INVALIDE });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  const initialiser = React.useCallback(async () => {
    const selection = lireSelection();
    if (selection) {
      setEtat({ phase: "selection", selection });
      return;
    }
    await verifierSession();
  }, [verifierSession]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void initialiser();
  }, [initialiser]);

  async function choisir(
    appartenance: AppartenanceActive,
    selectionTicket?: string,
  ) {
    if (cibleEnCours !== null || enDeconnexion) return;
    setAlerte(null);
    setPanneAction(null);
    setCibleEnCours(appartenance.tenant_id);

    const resultat = await selectionnerEtablissement(
      appartenance.tenant_id,
      selectionTicket,
    );

    if (resultat.ok) {
      // Purge puis rechargement complet : les données du nouvel établissement
      // sont rechargées sans aucun état résiduel de l'ancien.
      setDialogueCible(null);
      purgerCachesLocaux();
      naviguerVers("/espace");
      return;
    }

    setCibleEnCours(null);
    setDialogueCible(null);

    if (resultat.code === "TENANT_NOT_AUTHORIZED") {
      setAlerte(MESSAGE_NON_AUTORISE);
      return;
    }

    if (resultat.code === "SELECTION_TICKET_INVALID") {
      effacerSelection();
      setEtat({ phase: "expiree", issue: ISSUE_SELECTION_EXPIREE });
      return;
    }

    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree", issue: ISSUE_SESSION_INVALIDE });
      return;
    }

    if (resultat.code === "VALIDATION_ERROR") {
      setAlerte("Vérifiez l'établissement choisi et réessayez.");
      return;
    }

    setPanneAction({ appartenance, requestId: resultat.requestId });
  }

  async function seDeconnecter() {
    if (enDeconnexion || cibleEnCours !== null) return;
    setEnDeconnexion(true);
    try {
      await deconnecter();
    } finally {
      purgerCachesLocaux();
      naviguerVers("/connexion");
    }
  }

  if (etat.phase === "initialisation") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement de votre espace…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement de vos établissements n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void verifierSession();
        }}
      />
    );
  }

  if (etat.phase === "expiree") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="issue-expiree"
          className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              {etat.issue.titre}
            </p>
            <p className="text-small text-neutral-700">
              {etat.issue.description}
            </p>
          </div>
        </div>
        <Button
          type="button"
          className="w-full"
          onClick={() => naviguerVers("/connexion")}
        >
          Se reconnecter
        </Button>
      </div>
    );
  }

  const occupe = cibleEnCours !== null || enDeconnexion;
  const appartenances =
    etat.phase === "selection"
      ? etat.selection.memberships
      : etat.session.memberships;
  const email =
    etat.phase === "selection" ? etat.selection.email : etat.session.email;
  const ticket =
    etat.phase === "selection" ? etat.selection.selection_ticket : undefined;
  const courantId =
    etat.phase === "bascule" ? etat.session.tenant.tenant_id : null;

  return (
    <div className="flex flex-col gap-4">
      <p className="text-caption text-neutral-700">
        Connecté en tant que <span className="font-medium">{email}</span>
      </p>

      {alerte ? <BanniereErreur titre={alerte} /> : null}

      {panneAction ? (
        <ErrorState
          description="Le choix n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={panneAction.requestId}
          onRetry={() => {
            const cible = panneAction.appartenance;
            setPanneAction(null);
            void choisir(cible, ticket);
          }}
        />
      ) : null}

      <ul className="flex flex-col gap-3" aria-label="Établissements accessibles">
        {appartenances.map((appartenance) => {
          const courant = appartenance.tenant_id === courantId;
          const enCours = cibleEnCours === appartenance.tenant_id;
          const libelleAction = courant
            ? "Vous travaillez dans cet établissement."
            : etat.phase === "bascule"
              ? "Basculer vers cet établissement"
              : "Choisir cet établissement";

          return (
            <CarteEtablissement
              key={appartenance.membership_id}
              appartenance={appartenance}
              courant={courant}
              enCours={enCours}
              desactive={occupe}
              libelleAction={libelleAction}
              onChoisir={() => {
                if (etat.phase === "selection") {
                  void choisir(appartenance, etat.selection.selection_ticket);
                } else if (!courant) {
                  setAlerte(null);
                  setPanneAction(null);
                  setDialogueCible(appartenance);
                }
              }}
            />
          );
        })}
      </ul>

      {etat.phase === "bascule" && appartenances.length <= 1 ? (
        <p className="text-small text-neutral-700">
          Vous n&apos;êtes rattaché qu&apos;à cet établissement.
        </p>
      ) : null}

      <div className="flex flex-col gap-2 border-t border-neutral-200 pt-4">
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          loading={enDeconnexion}
          loadingText="Déconnexion…"
          disabled={cibleEnCours !== null}
          onClick={() => {
            void seDeconnecter();
          }}
        >
          Se déconnecter
        </Button>
      </div>

      {etat.phase === "bascule" ? (
        <ConfirmDialog
          open={dialogueCible !== null}
          onOpenChange={(ouvert) => {
            if (!ouvert && cibleEnCours === null) {
              setDialogueCible(null);
            }
          }}
          title="Changer d'établissement ?"
          description={
            <>
              <p>
                Vous allez quitter « {etat.session.tenant.tenant_name} » pour
                travailler dans « {dialogueCible?.tenant_name ?? ""} ».
              </p>
              <p>
                La session en cours sera fermée et les données locales de
                l&apos;ancien établissement seront effacées puis rechargées.
              </p>
            </>
          }
          confirmLabel="Changer d'établissement"
          loadingLabel="Changement en cours…"
          loading={cibleEnCours !== null}
          onConfirm={() => {
            if (dialogueCible) {
              void choisir(dialogueCible);
            }
          }}
        />
      ) : null}
    </div>
  );
}
