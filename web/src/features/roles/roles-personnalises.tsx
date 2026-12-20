"use client";

import * as React from "react";
import {
  CircleAlert,
  CircleCheck,
  Plus,
  Shield,
  ShieldCheck,
  UserCheck,
} from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  listerRolesPersonnalises,
  type RolePersonnalise,
} from "@/lib/api/roles";
import { naviguerVers } from "@/lib/navigation";
import { decrirePortee } from "@/lib/roles/portee";

/**
 * Rôles personnalisés de l'établissement (US-03-02, US-03-03, FR-IAM-005,
 * FR-IAM-008, UX-IAM-04).
 *
 * Liste les rôles composés par l'établissement via le BFF : nom, code, état
 * (actif / désactivé), utilisation (invitations en attente ou acceptées),
 * permissions sélectionnées et leur portée (« Établissement » ou cibles
 * restreintes : école, campus, niveau, grade, section, classe). Chaque rôle
 * s'ouvre dans l'éditeur ; « Créer un rôle » mène au formulaire de création.
 * Une session invalide ramène à la connexion ; une panne propose
 * « Réessayer ».
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "liste"; roles: RolePersonnalise[] }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

export function RolesPersonnalises() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await listerRolesPersonnalises();
    if (resultat.ok) {
      setEtat({ phase: "liste", roles: resultat.donnees });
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

  if (etat.phase === "chargement") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement des rôles personnalisés…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement des rôles personnalisés n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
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
              Connectez-vous à nouveau pour composer les rôles de votre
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

  const { roles } = etat;

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-small text-neutral-700">
          {roles.length === 0
            ? "Aucun rôle personnalisé n'est encore défini pour votre établissement."
            : `${roles.length} rôle${roles.length > 1 ? "s" : ""} personnalisé${roles.length > 1 ? "s" : ""} : permissions de tenant uniquement, portée Établissement ou restreinte.`}
        </p>
        <Button
          type="button"
          onClick={() => naviguerVers("/roles/personnalises/nouveau")}
        >
          <Plus aria-hidden="true" className="size-4" />
          Créer un rôle
        </Button>
      </div>

      {roles.length === 0 ? (
        <EmptyState
          icon={ShieldCheck}
          title="Aucun rôle personnalisé"
          description="Composez un rôle à partir des permissions de votre établissement pour adapter les accès aux besoins de l'école."
          action={
            <Button
              type="button"
              onClick={() => naviguerVers("/roles/personnalises/nouveau")}
            >
              <Plus aria-hidden="true" className="size-4" />
              Créer un rôle
            </Button>
          }
        />
      ) : (
        <ul className="flex flex-col gap-4">
          {roles.map((role) => (
            <li key={role.id}>
              <article
                data-slot="role-personnalise"
                className="flex flex-col gap-3 rounded-md border border-neutral-200 bg-neutral-50 p-4"
              >
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="flex flex-col gap-0.5">
                    <h2 className="text-body font-semibold text-neutral-950">
                      {role.name}
                    </h2>
                    <p className="text-caption text-neutral-700">
                      <code>{role.code}</code>
                    </p>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    {role.active ? (
                      <StatusBadge tone="success" icon={CircleCheck}>
                        Actif
                      </StatusBadge>
                    ) : (
                      <StatusBadge tone="neutral" icon={CircleAlert}>
                        Désactivé
                      </StatusBadge>
                    )}
                    <StatusBadge tone="info" icon={Shield}>
                      {role.scope === "tenant"
                        ? "Établissement"
                        : decrirePortee(role.scopes)}
                    </StatusBadge>
                    {role.used ? (
                      <StatusBadge tone="warning" icon={UserCheck}>
                        Utilisé ({role.used_count})
                      </StatusBadge>
                    ) : (
                      <StatusBadge tone="neutral" icon={UserCheck}>
                        Non utilisé
                      </StatusBadge>
                    )}
                  </div>
                </div>

                <p className="text-small text-neutral-700">
                  {role.description}
                </p>

                <div className="flex flex-col gap-1">
                  <p className="text-caption font-medium text-neutral-700">
                    Permissions sélectionnées ({role.permissions.length}) —
                    portée : {decrirePortee(role.scopes)}
                  </p>
                  <ul
                    aria-label={`Permissions du rôle ${role.name}`}
                    className="flex flex-wrap gap-1"
                  >
                    {role.permissions.map((permission) => (
                      <li key={permission}>
                        <code className="rounded-sm bg-neutral-100 px-1.5 py-0.5 text-caption text-neutral-700">
                          {permission}
                        </code>
                      </li>
                    ))}
                  </ul>
                </div>

                <div>
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    onClick={() =>
                      naviguerVers(`/roles/personnalises/${role.id}`)
                    }
                  >
                    Ouvrir
                  </Button>
                </div>
              </article>
            </li>
          ))}
        </ul>
      )}

      <div className="flex flex-col gap-2">
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          onClick={() => naviguerVers("/roles")}
        >
          Voir les rôles système
        </Button>
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          onClick={() => naviguerVers("/espace")}
        >
          Retour à mon espace
        </Button>
      </div>
    </div>
  );
}
