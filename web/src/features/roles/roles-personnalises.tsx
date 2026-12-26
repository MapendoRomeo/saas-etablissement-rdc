"use client";

import * as React from "react";
import { ChevronRight, CircleSlash, Plus, ShieldCheck } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { SessionExpiree } from "@/features/compte/etats-acces";
import { DroitsDuRole } from "@/features/roles/droits-lisibles";
import { aUnEffet } from "@/features/roles/permissions-lisibles";
import {
  listerRolesPersonnalises,
  type RolePersonnalise,
} from "@/lib/api/roles";
import { naviguerVers } from "@/lib/navigation";
import { PorteeNommee } from "@/features/roles/cibles";
import { MarqueSecondFacteur } from "@/features/roles/second-facteur-impose";

/**
 * Rôles personnalisés de l'établissement (US-03-02, US-03-03, FR-IAM-005,
 * FR-IAM-008, UX-IAM-04).
 *
 * Liste les rôles composés par l'établissement via le BFF : nom, code, état
 * (actif / désactivé), utilisation (invitations en attente ou acceptées),
 * permissions en français par domaine et leur portée (« Établissement » ou
 * cibles restreintes : école, campus, niveau, grade, section, classe). Toute
 * la ligne ouvre l'éditeur ; « Créer un rôle » mène au formulaire de création.
 * Une session invalide ramène à la connexion ; une panne propose
 * « Réessayer ».
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "liste"; roles: RolePersonnalise[] }
  | { phase: "expiree" }
  | { phase: "panne"; requestId?: string };

function creerRole() {
  naviguerVers("/roles/personnalises/nouveau");
}

function phraseNombre(nombre: number): string {
  if (nombre === 0) {
    return "Aucun rôle personnalisé n'est encore défini pour votre établissement.";
  }
  const s = nombre > 1 ? "s" : "";
  return `${nombre} rôle${s} personnalisé${s} : permissions de tenant uniquement, portée Établissement ou restreinte.`;
}

function LigneRole({ role }: { role: RolePersonnalise }) {
  return (
    <article
      data-slot="role-personnalise"
      className="group/role relative -mx-4 grid gap-x-8 gap-y-5 rounded-lg px-4 py-6 transition-colors hover:bg-structure lg:grid-cols-[17rem_minmax(0,1fr)]"
    >
      <div className="flex min-w-0 flex-col items-start gap-2">
        <h2 className="text-headline font-semibold break-words">
          {role.name}
        </h2>
        <p className="text-small text-texte-2">{role.description}</p>
        <p className="flex flex-wrap gap-x-4 gap-y-1 text-small">
          {role.active ? (
            <Statut>Actif</Statut>
          ) : (
            <Statut ton="neutral" icone={CircleSlash}>
              Désactivé
            </Statut>
          )}
          <Statut>
            {role.used ? `Utilisé (${role.used_count})` : "Non utilisé"}
          </Statut>
          {role.mfa_required ? <MarqueSecondFacteur /> : null}
        </p>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          className="-ml-3.5 after:absolute after:inset-0 after:rounded-lg hover:bg-transparent active:scale-100 active:bg-transparent"
          onClick={() => naviguerVers(`/roles/personnalises/${role.id}`)}
        >
          Ouvrir
          <ChevronRight
            aria-hidden="true"
            className="size-4 transition-transform duration-200 ease-out group-hover/role:translate-x-0.5"
          />
        </Button>
      </div>
      <div className="flex min-w-0 flex-col gap-4">
        <p className="text-small break-words text-texte-2">
          Permissions sélectionnées ({role.permissions.filter(aUnEffet).length}) — portée :{" "}
          <PorteeNommee scopes={role.scopes} />
        </p>
        <DroitsDuRole
          permissions={role.permissions}
          libelle={`Permissions du rôle ${role.name}`}
          className="xl:columns-2"
        />
      </div>
    </article>
  );
}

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

  const roles = etat.phase === "liste" ? etat.roles : null;

  return (
    <>
      <EntetePage
        titre="Rôles personnalisés"
        precision={roles?.length}
        contexte={roles ? phraseNombre(roles.length) : undefined}
        actions={
          <>
            <Button
              type="button"
              variant="secondary"
              onClick={() => naviguerVers("/roles")}
            >
              Voir les rôles système
            </Button>
            <Button type="button" onClick={creerRole}>
              <Plus aria-hidden="true" className="size-4.5" />
              Créer un rôle
            </Button>
          </>
        }
      />

      {etat.phase === "chargement" ? (
        <SkeletonTable
          rows={4}
          columns={3}
          label="Chargement des rôles personnalisés…"
        />
      ) : null}

      {etat.phase === "panne" ? (
        <ErrorState
          description="Le chargement des rôles personnalisés n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void charger();
          }}
        />
      ) : null}

      {etat.phase === "expiree" ? (
        <SessionExpiree>
          Connectez-vous à nouveau pour composer les rôles de votre
          établissement.
        </SessionExpiree>
      ) : null}

      {roles?.length === 0 ? (
        <EmptyState
          icon={ShieldCheck}
          title="Aucun rôle personnalisé"
          description="Composez un rôle à partir des permissions de votre établissement pour adapter les accès aux besoins de l'école."
          action={
            <Button type="button" variant="secondary" onClick={creerRole}>
              <Plus aria-hidden="true" className="size-4.5" />
              Créer un rôle
            </Button>
          }
        />
      ) : null}

      {roles && roles.length > 0 ? (
        <ul className="flex flex-col divide-y divide-separateur">
          {roles.map((role) => (
            <li key={role.id}>
              <LigneRole role={role} />
            </li>
          ))}
        </ul>
      ) : null}
    </>
  );
}
