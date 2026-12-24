"use client";

import * as React from "react";
import { Building2, CircleAlert, CircleCheck, Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  changerStatutTenant,
  listerTenants,
  type EtablissementPlateforme,
  type TransitionTenant,
} from "@/lib/api/plateforme";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import {
  libelleStatutTenant,
  messageErreurCycleVie,
} from "@/features/plateforme/messages-plateforme";

/**
 * Liste des établissements et pilotage de leur cycle de vie (US-05-02,
 * FR-SAAS-004, FR-SAAS-005, UX-PLT-04).
 *
 * L'administrateur de plateforme consulte statut, domaine et dates de chaque
 * établissement puis applique une transition motivée (`activate`, `suspend`,
 * `reactivate`, `archive`) : le motif est obligatoire (5 à 500 caractères) et
 * chaque changement est audité. Une suspension ou un archivage indique le
 * nombre de sessions actives révoquées. L'archivage est un état terminal qui
 * interdit toute écriture sans supprimer les données.
 */

type EtatEcran =
  | "chargement"
  | "pret"
  | "expiree"
  | "interdit"
  | "indisponible";

type ActionDisponible = {
  transition: TransitionTenant;
  libelle: string;
};

function actionsPourStatut(statut: string): ActionDisponible[] {
  switch (statut) {
    case "configuration":
    case "pending":
      return [
        { transition: "activate", libelle: "Activer" },
        { transition: "archive", libelle: "Archiver" },
      ];
    case "active":
    case "past_due":
      return [
        { transition: "suspend", libelle: "Suspendre" },
        { transition: "archive", libelle: "Archiver" },
      ];
    case "suspended":
      return [
        { transition: "reactivate", libelle: "Réactiver" },
        { transition: "archive", libelle: "Archiver" },
      ];
    default:
      return [];
  }
}

function libelleTransition(transition: TransitionTenant): string {
  switch (transition) {
    case "activate":
      return "Établissement activé";
    case "suspend":
      return "Établissement suspendu";
    case "reactivate":
      return "Établissement réactivé";
    case "archive":
      return "Établissement archivé";
  }
}

function CarteEtablissement({
  tenant,
  onMiseAJour,
  onSessionExpiree,
}: {
  tenant: EtablissementPlateforme;
  onMiseAJour: (tenant: EtablissementPlateforme) => void;
  onSessionExpiree: () => void;
}) {
  const actions = actionsPourStatut(tenant.status);
  const [transition, setTransition] = React.useState<TransitionTenant>(
    actions[0]?.transition ?? "activate",
  );
  const [motif, setMotif] = React.useState("");
  const [erreur, setErreur] = React.useState<string | null>(null);
  const [succes, setSucces] = React.useState<string | null>(null);
  const [envoi, setEnvoi] = React.useState(false);
  const transitionEffective = actions.some(
    (action) => action.transition === transition,
  )
    ? transition
    : (actions[0]?.transition ?? "activate");

  async function soumettre(evenement: React.FormEvent<HTMLFormElement>) {
    evenement.preventDefault();
    if (envoi || actions.length === 0) return;
    const motifNettoye = motif.trim();
    const longueur = [...motifNettoye].length;
    if (longueur < 5 || longueur > 500) {
      setErreur(
        "Le motif du changement d'état doit contenir entre 5 et 500 caractères.",
      );
      setSucces(null);
      return;
    }
    setEnvoi(true);
    setErreur(null);
    setSucces(null);
    try {
      const reponse = await changerStatutTenant(
        tenant.id,
        transitionEffective,
        motifNettoye,
      );
      if (reponse.ok) {
        const sessions =
          reponse.sessionsRevoked > 0
            ? ` ${reponse.sessionsRevoked} session(s) active(s) révoquée(s).`
            : "";
        setSucces(
          `${libelleTransition(transitionEffective)} : l'établissement est désormais « ${libelleStatutTenant(reponse.tenant.status)} ».${sessions}`,
        );
        setMotif("");
        onMiseAJour(reponse.tenant);
        return;
      }
      if (reponse.code === "SESSION_INVALID") {
        onSessionExpiree();
        return;
      }
      setErreur(messageErreurCycleVie(reponse.code));
    } finally {
      setEnvoi(false);
    }
  }

  const inputId = `motif-${tenant.id}`;
  const selectId = `transition-${tenant.id}`;

  return (
    <article
      data-slot="etablissement"
      className="flex flex-col gap-4 rounded-md border border-neutral-200 bg-surface p-5 shadow-elevation-1"
    >
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <Building2
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-neutral-700"
          />
          <div className="flex flex-col gap-1">
            <h2 className="text-subheading font-semibold text-neutral-950">
              {tenant.name}
            </h2>
            <p className="text-caption text-neutral-700">
              {tenant.code}
              {tenant.domain ? ` · ${tenant.domain}` : ""}
            </p>
          </div>
        </div>
        <span
          data-slot="statut-tenant"
          className="rounded-sm border border-neutral-300 bg-neutral-100 px-2 py-1 text-caption font-medium text-neutral-950"
        >
          {libelleStatutTenant(tenant.status)}
        </span>
      </header>

      <dl className="grid grid-cols-1 gap-2 text-small text-neutral-700 sm:grid-cols-2">
        <div>
          <dt className="font-medium text-neutral-950">Créé le</dt>
          <dd>
            {formatDate(tenant.created_at)} à {formatTime(tenant.created_at)}
          </dd>
        </div>
        {tenant.activated_at ? (
          <div>
            <dt className="font-medium text-neutral-950">Activé le</dt>
            <dd>
              {formatDate(tenant.activated_at)} à {formatTime(tenant.activated_at)}
            </dd>
          </div>
        ) : null}
        {tenant.suspended_at ? (
          <div>
            <dt className="font-medium text-neutral-950">Suspendu le</dt>
            <dd>
              {formatDate(tenant.suspended_at)} à {formatTime(tenant.suspended_at)}
            </dd>
          </div>
        ) : null}
        {tenant.archived_at ? (
          <div>
            <dt className="font-medium text-neutral-950">Archivé le</dt>
            <dd>
              {formatDate(tenant.archived_at)} à {formatTime(tenant.archived_at)}
            </dd>
          </div>
        ) : null}
      </dl>

      {actions.length > 0 ? (
        <form className="flex flex-col gap-3" onSubmit={soumettre} noValidate>
          <div className="flex flex-col gap-1">
            <label
              htmlFor={selectId}
              className="text-small font-medium text-neutral-950"
            >
              Transition pour {tenant.name}
            </label>
            <select
              id={selectId}
              value={transitionEffective}
              onChange={(evenement) =>
                setTransition(evenement.target.value as TransitionTenant)
              }
              className="h-10 rounded-sm border border-neutral-300 bg-surface px-3 text-small text-neutral-950"
            >
              {actions.map((action) => (
                <option key={action.transition} value={action.transition}>
                  {action.libelle}
                </option>
              ))}
            </select>
          </div>
          <div className="flex flex-col gap-1">
            <label
              htmlFor={inputId}
              className="text-small font-medium text-neutral-950"
            >
              Motif du changement d&apos;état ({tenant.name})
            </label>
            <Input
              id={inputId}
              value={motif}
              onChange={(evenement) => setMotif(evenement.target.value)}
              maxLength={500}
              placeholder="Ex. Suspension pour impayés"
            />
          </div>
          {erreur ? (
            <div
              role="alert"
              data-slot="erreur-cycle-vie"
              className="flex items-start gap-2 rounded-sm border border-danger-600 bg-danger-bg px-3 py-2 text-small text-neutral-950"
            >
              <CircleAlert
                aria-hidden="true"
                className="mt-0.5 size-4 shrink-0 text-danger-600"
              />
              <span>{erreur}</span>
            </div>
          ) : null}
          {succes ? (
            <div
              role="status"
              data-slot="succes-cycle-vie"
              className="flex items-start gap-2 rounded-sm border border-success-600 bg-success-bg px-3 py-2 text-small text-neutral-950"
            >
              <CircleCheck
                aria-hidden="true"
                className="mt-0.5 size-4 shrink-0 text-success-600"
              />
              <span>{succes}</span>
            </div>
          ) : null}
          <Button type="submit" disabled={envoi} className="self-start">
            {envoi ? "Enregistrement…" : "Appliquer la transition"}
          </Button>
        </form>
      ) : (
        <p className="text-small text-neutral-700">
          Établissement archivé : les écritures sont interdites et les données
          sont conservées selon la politique de rétention. Aucune transition
          n&apos;est possible depuis cet état.
        </p>
      )}
    </article>
  );
}

export function ListeEtablissements() {
  const [etat, setEtat] = React.useState<EtatEcran>("chargement");
  const [tenants, setTenants] = React.useState<EtablissementPlateforme[]>([]);
  const [erreurChargement, setErreurChargement] = React.useState<string | null>(
    null,
  );
  const [rechargement, setRechargement] = React.useState(0);

  React.useEffect(() => {
    let actif = true;
    (async () => {
      const reponse = await listerTenants();
      if (!actif) return;
      if (reponse.ok) {
        setTenants(reponse.tenants);
        setEtat("pret");
        return;
      }
      if (reponse.code === "SESSION_INVALID") {
        setEtat("expiree");
        return;
      }
      if (reponse.code === "FORBIDDEN") {
        setEtat("interdit");
        return;
      }
      setErreurChargement(messageErreurCycleVie(reponse.code));
      setEtat("indisponible");
    })();
    return () => {
      actif = false;
    };
  }, [rechargement]);

  function mettreAJour(tenantMisAJour: EtablissementPlateforme) {
    setTenants((courants) =>
      courants.map((tenant) =>
        tenant.id === tenantMisAJour.id ? tenantMisAJour : tenant,
      ),
    );
  }

  if (etat === "expiree") {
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
              Connectez-vous à nouveau pour gérer les établissements.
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

  if (etat === "interdit") {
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
            Vous n&apos;avez pas la permission de plateforme requise pour
            consulter les établissements.
          </p>
        </div>
      </div>
    );
  }

  if (etat === "indisponible") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="liste-indisponible"
          className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              Liste indisponible
            </p>
            <p className="text-small text-neutral-700">
              {erreurChargement}
            </p>
          </div>
        </div>
        <Button
          type="button"
          variant="secondary"
          className="self-start"
          onClick={() => {
            setEtat("chargement");
            setErreurChargement(null);
            setRechargement((valeur) => valeur + 1);
          }}
        >
          Réessayer
        </Button>
      </div>
    );
  }

  if (etat === "chargement") {
    return (
      <p role="status" className="text-body text-neutral-700">
        Chargement des établissements…
      </p>
    );
  }

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-small text-neutral-700">
          {tenants.length} établissement(s) sur la plateforme.
        </p>
        <Button
          type="button"
          onClick={() => naviguerVers("/plateforme/etablissements/nouveau")}
        >
          <Plus aria-hidden="true" className="size-4" />
          Créer un établissement
        </Button>
      </div>
      {tenants.length === 0 ? (
        <p
          data-slot="liste-vide"
          className="rounded-md border border-neutral-200 bg-surface p-5 text-small text-neutral-700"
        >
          Aucun établissement n&apos;est encore enregistré sur la plateforme.
        </p>
      ) : (
        <div className="flex flex-col gap-4">
          {tenants.map((tenant) => (
            <CarteEtablissement
              key={tenant.id}
              tenant={tenant}
              onMiseAJour={mettreAJour}
              onSessionExpiree={() => setEtat("expiree")}
            />
          ))}
        </div>
      )}
    </div>
  );
}
