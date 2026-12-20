"use client";

import * as React from "react";
import { CircleAlert, School } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { listerRolesSysteme, type RoleSysteme } from "@/lib/api/roles";
import { naviguerVers } from "@/lib/navigation";

/**
 * Rôles système de l'établissement (US-03-01, FR-IAM-004, FR-IAM-012,
 * PRD § 9) : consultés en lecture seule via le BFF, avec leurs permissions
 * non modifiables par un tenant. Les rôles globaux SaaS ne sont jamais
 * exposés. Une session invalide ramène à la connexion ; une panne propose
 * « Réessayer ».
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "liste"; roles: RoleSysteme[] }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

export function RolesSysteme() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await listerRolesSysteme();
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
        Chargement des rôles système…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement des rôles système n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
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
              Connectez-vous à nouveau pour consulter les rôles de votre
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
      <p className="text-small text-neutral-700">
        {roles.length} rôles système sont fournis prêts à l&apos;emploi. Leurs
        permissions ne sont pas modifiables par l&apos;établissement.
      </p>

      <ul className="flex flex-col gap-4">
        {roles.map((role) => (
          <li key={role.code}>
            <article className="flex flex-col gap-2 rounded-md border border-neutral-200 bg-neutral-50 p-4">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="flex flex-col gap-0.5">
                  <h2 className="text-body font-semibold text-neutral-950">
                    {role.name}
                  </h2>
                  <p className="text-caption text-neutral-700">
                    <code>{role.code}</code>
                  </p>
                </div>
                {role.secondary_only ? (
                  <StatusBadge tone="info" icon={School}>
                    Secondaire uniquement
                  </StatusBadge>
                ) : null}
              </div>

              <p className="text-small text-neutral-700">{role.description}</p>

              {role.permissions.length === 0 ? (
                <p className="text-small text-neutral-700">
                  Aucune permission implicite.
                </p>
              ) : (
                <details className="rounded-md border border-neutral-200 bg-surface px-3 py-2">
                  <summary className="cursor-pointer text-small font-medium text-brand-700">
                    Permissions ({role.permissions.length})
                  </summary>
                  <ul className="mt-2 flex flex-col gap-1">
                    {role.permissions.map((permission) => (
                      <li
                        key={permission}
                        className="text-caption text-neutral-700"
                      >
                        <code>{permission}</code>
                      </li>
                    ))}
                  </ul>
                </details>
              )}
            </article>
          </li>
        ))}
      </ul>

      <div className="flex flex-col gap-2">
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          onClick={() => naviguerVers("/roles/personnalises")}
        >
          Rôles personnalisés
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
