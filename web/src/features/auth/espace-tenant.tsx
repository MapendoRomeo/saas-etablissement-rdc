"use client";

import * as React from "react";
import { CircleAlert } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { Button } from "@/components/ui/button";
import {
  chargerSession,
  deconnecter,
  type SessionCourante,
} from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import { naviguerVers } from "@/lib/navigation";

/**
 * Espace de l'établissement courant (US-02-04, UX-AUTH-02, B.11) : vérifie la
 * session auprès du BFF (le serveur contrôle à nouveau l'appartenance, le
 * statut du compte, du tenant et de la session), affiche l'établissement actif
 * et propose « Changer d'établissement » (écran de sélection, confirmation
 * explicite pour une bascule) et « Se déconnecter ». Une session invalide
 * ramène à la connexion ; une panne propose « Réessayer ».
 *
 * Les modules métier de l'établissement (élèves, scolarité, finances…) seront
 * ajoutés par les épopées suivantes. L'accès à la configuration de
 * l'authentification multifacteur (US-02-08, UX-AUTH-03) et au catalogue des
 * rôles système (US-03-01, FR-IAM-004) est proposé depuis cet écran.
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "session"; session: SessionCourante }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

export function EspaceTenant() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [enDeconnexion, setEnDeconnexion] = React.useState(false);
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await chargerSession();
    if (resultat.ok) {
      setEtat({ phase: "session", session: resultat.donnees });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  async function seDeconnecter() {
    if (enDeconnexion) return;
    setEnDeconnexion(true);
    try {
      await deconnecter();
    } finally {
      purgerCachesLocaux();
      naviguerVers("/connexion");
    }
  }

  if (etat.phase === "chargement") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement de votre espace…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement de votre espace n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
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
              Connectez-vous à nouveau pour accéder à votre établissement.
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

  const { session } = etat;

  return (
    <div className="flex flex-col gap-4">
      <p className="text-caption text-neutral-700">
        Connecté en tant que{" "}
        <span className="font-medium">{session.email}</span>
      </p>

      <div
        data-slot="etablissement-courant"
        className="flex flex-col gap-1 rounded-md border border-brand-700 bg-brand-50 px-4 py-4"
      >
        <p className="text-caption font-medium text-brand-700">
          Établissement actuel
        </p>
        <p className="text-body font-semibold text-neutral-950">
          {session.tenant.tenant_name}
        </p>
      </div>

      <p className="text-small text-neutral-700">
        Les modules de gestion de votre établissement seront ajoutés dans les
        prochaines mises à jour.
      </p>

      <div className="flex flex-col gap-2">
        <Button
          type="button"
          className="w-full"
          disabled={enDeconnexion}
          onClick={() => naviguerVers("/connexion/etablissement")}
        >
          Changer d&apos;établissement
        </Button>
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          disabled={enDeconnexion}
          onClick={() => naviguerVers("/mfa/configuration")}
        >
          Authentification multifacteur
        </Button>
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          disabled={enDeconnexion}
          onClick={() => naviguerVers("/roles")}
        >
          Rôles et permissions
        </Button>
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          loading={enDeconnexion}
          loadingText="Déconnexion…"
          onClick={() => {
            void seDeconnecter();
          }}
        >
          Se déconnecter
        </Button>
      </div>
    </div>
  );
}
