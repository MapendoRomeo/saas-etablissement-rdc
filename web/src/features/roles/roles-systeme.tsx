"use client";

import * as React from "react";
import { ChevronDown, School } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { SessionExpiree } from "@/features/compte/etats-acces";
import { DomainesDuRole, DroitsDuRole } from "@/features/roles/droits-lisibles";
import { aUnEffet } from "@/features/roles/permissions-lisibles";
import { MarqueSecondFacteur } from "@/features/roles/second-facteur-impose";
import { listerRolesSysteme, type RoleSysteme } from "@/lib/api/roles";
import { naviguerVers } from "@/lib/navigation";
import { cn } from "@/lib/utils";

/**
 * Rôles système de l'établissement (US-03-01, FR-IAM-004, FR-IAM-012,
 * PRD § 9) : consultés en lecture seule via le BFF, avec leurs permissions
 * non modifiables par un tenant. Chaque rôle montre d'abord les domaines qu'il
 * ouvre, à la couleur de leur cahier ; le détail dit, en français, ce que la
 * personne pourra faire. Les rôles globaux SaaS ne sont jamais exposés. Une
 * session invalide ramène à la connexion ; une panne propose « Réessayer ».
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "liste"; roles: RoleSysteme[] }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

function LigneRole({ role }: { role: RoleSysteme }) {
  const [ouvert, setOuvert] = React.useState(false);
  const idDetail = React.useId();
  const nombre = role.permissions.filter(aUnEffet).length;

  return (
    <article className="flex flex-col">
      <div
        className={cn(
          "group/role relative -mx-4 grid gap-x-8 gap-y-3 rounded-lg px-4 py-5 transition-colors lg:grid-cols-[15rem_minmax(0,1fr)_auto]",
          nombre > 0 && "hover:bg-structure",
          ouvert && "bg-structure",
        )}
      >
        <div className="flex min-w-0 flex-col gap-0.5">
          <h2 className="text-headline font-semibold break-words">
            {role.name}
          </h2>
          {role.secondary_only ? (
            <Statut ton="info" icone={School} className="mt-1 text-caption">
              Secondaire uniquement
            </Statut>
          ) : null}
          {role.mfa_required ? (
            <MarqueSecondFacteur className="mt-1 text-caption" />
          ) : null}
        </div>
        <div className="flex min-w-0 flex-col gap-3">
          <p className="max-w-texte text-small text-texte-2">
            {role.description}
          </p>
          {nombre === 0 ? (
            <p className="text-small text-texte-3">
              Aucune permission implicite.
            </p>
          ) : (
            <DomainesDuRole
              permissions={role.permissions}
              libelle={`Domaines ouverts par le rôle ${role.name}`}
            />
          )}
        </div>
        {nombre > 0 ? (
          // Le bouton couvre la ligne : on ouvre un rôle d'où l'on clique.
          <button
            type="button"
            aria-expanded={ouvert}
            aria-controls={idDetail}
            onClick={() => setOuvert((avant) => !avant)}
            className="inline-flex min-h-11 items-center gap-1.5 self-start text-small font-semibold text-action after:absolute after:inset-0 after:rounded-lg md:min-h-7"
          >
            <span>Permissions ({nombre})</span>
            <ChevronDown
              aria-hidden="true"
              className={cn(
                "size-4 transition-transform duration-200 ease-out",
                ouvert && "rotate-180",
              )}
            />
          </button>
        ) : null}
      </div>
      {ouvert ? (
        <div id={idDetail} className="animate-page pt-6 pb-8">
          <DroitsDuRole
            permissions={role.permissions}
            libelle={`Permissions du rôle ${role.name}`}
          />
        </div>
      ) : null}
    </article>
  );
}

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

  const roles = etat.phase === "liste" ? etat.roles : null;

  return (
    <>
      <EntetePage
        titre="Rôles système"
        precision={roles?.length}
        contexte={
          roles
            ? `${roles.length} rôles système sont fournis prêts à l'emploi. Leurs permissions ne sont pas modifiables par l'établissement.`
            : undefined
        }
        actions={
          <Button
            type="button"
            variant="secondary"
            onClick={() => naviguerVers("/roles/personnalises")}
          >
            Rôles personnalisés
          </Button>
        }
      />

      {etat.phase === "chargement" ? (
        <SkeletonTable
          rows={8}
          columns={3}
          label="Chargement des rôles système…"
        />
      ) : null}

      {etat.phase === "panne" ? (
        <ErrorState
          description="Le chargement des rôles système n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void charger();
          }}
        />
      ) : null}

      {etat.phase === "expiree" ? (
        <SessionExpiree>
          Connectez-vous à nouveau pour consulter les rôles de votre
          établissement.
        </SessionExpiree>
      ) : null}

      {roles ? (
        <ul className="flex flex-col divide-y divide-separateur">
          {roles.map((role) => (
            <li key={role.code}>
              <LigneRole role={role} />
            </li>
          ))}
        </ul>
      ) : null}
    </>
  );
}
