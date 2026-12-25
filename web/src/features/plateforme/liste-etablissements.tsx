"use client";

import * as React from "react";
import {
  Archive,
  ChevronDown,
  CirclePause,
  Clock,
  Plus,
  type LucideIcon,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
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

/** Un établissement actif s'écrit simplement ; le reste se signale. */
const SIGNAUX: Record<string, { ton: StatusTone; icone: LucideIcon }> = {
  configuration: { ton: "info", icone: Clock },
  pending: { ton: "info", icone: Clock },
  past_due: { ton: "warning", icone: Clock },
  suspended: { ton: "danger", icone: CirclePause },
  archived: { ton: "neutral", icone: Archive },
};

function StatutEtablissement({ statut }: { statut: string }) {
  const signal = SIGNAUX[statut];
  return (
    <Statut ton={signal?.ton} icone={signal?.icone}>
      {libelleStatutTenant(statut)}
    </Statut>
  );
}

/** Dates du cycle de vie, de la plus récente à la création. */
function historiqueDe(tenant: EtablissementPlateforme): string {
  const le = (texte: string, date: string) =>
    `${texte} le ${formatDate(date)} à ${formatTime(date)}`;
  return [
    tenant.archived_at && le("Archivé", tenant.archived_at),
    tenant.suspended_at && le("Suspendu", tenant.suspended_at),
    tenant.activated_at && le("Activé", tenant.activated_at),
    le("Créé", tenant.created_at),
  ]
    .filter(Boolean)
    .join(" · ");
}

function LigneEtablissement({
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
      className="relative flex flex-col gap-3 border-b border-separateur py-5 last:border-b-0 md:gap-0"
    >
      {/* À partir de 768 px, « Changer l'état » se place au bout de la ligne. */}
      <header className="flex items-start gap-4 md:pr-42">
        <Initiales nom={tenant.name} className="mt-0.5" />
        <div className="flex min-w-0 flex-1 flex-col gap-x-4 gap-y-1.5 md:flex-row md:justify-between">
          <div className="flex min-w-0 flex-col gap-0.5">
            <h2 className="text-headline font-semibold break-words text-texte-1">
              {tenant.name}
            </h2>
            <p className="text-small break-words text-texte-2">
              {tenant.code}
              {tenant.domain ? ` · ${tenant.domain}` : ""}
            </p>
            <p className="text-caption text-texte-3">{historiqueDe(tenant)}</p>
          </div>
          <span
            data-slot="statut-tenant"
            className="shrink-0 text-small md:pt-2"
          >
            <StatutEtablissement statut={tenant.status} />
          </span>
        </div>
      </header>

      {actions.length > 0 ? (
        <details className="group/etat pl-13">
          <summary className="inline-flex min-h-11 cursor-pointer list-none items-center rounded-full bg-survol px-4.5 text-small font-semibold text-texte-1 transition-colors select-none group-open/etat:bg-selection hover:bg-selection md:absolute md:top-5 md:right-0 md:min-h-9 [&::-webkit-details-marker]:hidden">
            Changer l&apos;état
          </summary>
          <form
            className="flex max-w-formulaire flex-col gap-4 pt-4"
            onSubmit={soumettre}
            noValidate
          >
            <div className="flex flex-col gap-1.5">
              <label htmlFor={selectId} className="text-small font-semibold">
                Transition pour {tenant.name}
              </label>
              <span className="relative flex">
                <select
                  id={selectId}
                  value={transitionEffective}
                  onChange={(evenement) =>
                    setTransition(evenement.target.value as TransitionTenant)
                  }
                  className="h-11 w-full appearance-none rounded-md border border-bordure-champ bg-fond pr-10 pl-3.5 text-body text-texte-1"
                >
                  {actions.map((action) => (
                    <option key={action.transition} value={action.transition}>
                      {action.libelle}
                    </option>
                  ))}
                </select>
                <ChevronDown
                  aria-hidden="true"
                  className="pointer-events-none absolute top-1/2 right-3.5 size-4.5 -translate-y-1/2 text-texte-3"
                />
              </span>
            </div>
            <div className="flex flex-col gap-1.5">
              <label htmlFor={inputId} className="text-small font-semibold">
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
            {erreur ? <Alerte ton="danger" titre={erreur} /> : null}
            {succes ? <Alerte ton="succes" titre={succes} /> : null}
            <Button type="submit" disabled={envoi} className="self-start">
              {envoi ? "Enregistrement…" : "Appliquer la transition"}
            </Button>
          </form>
        </details>
      ) : (
        <p className="max-w-texte text-small text-texte-2 pl-13 md:pt-3">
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

  const creer = (
    <Button
      type="button"
      onClick={() => naviguerVers("/plateforme/etablissements/nouveau")}
    >
      <Plus aria-hidden="true" className="size-4.5" />
      Créer un établissement
    </Button>
  );
  const nombre = etat === "pret" ? tenants.length : 0;

  function contenu() {
    if (etat === "expiree") {
      return (
        <Alerte
          ton="danger"
          titre="Votre session n'est pas valide."
          action={
            <Button type="button" onClick={() => naviguerVers("/connexion")}>
              Se connecter
            </Button>
          }
        >
          Connectez-vous à nouveau pour gérer les établissements.
        </Alerte>
      );
    }

    if (etat === "interdit") {
      return (
        <Alerte ton="danger" titre="Accès non autorisé">
          Vous n&apos;avez pas la permission de plateforme requise pour consulter
          les établissements.
        </Alerte>
      );
    }

    if (etat === "indisponible") {
      return (
        <Alerte
          ton="danger"
          titre="Liste indisponible"
          action={
            <Button
              type="button"
              variant="secondary"
              onClick={() => {
                setEtat("chargement");
                setErreurChargement(null);
                setRechargement((valeur) => valeur + 1);
              }}
            >
              Réessayer
            </Button>
          }
        >
          {erreurChargement}
        </Alerte>
      );
    }

    if (etat === "chargement") return <SkeletonTable rows={4} columns={3} />;

    if (tenants.length === 0) {
      return (
        <EmptyState
          title="Aucun établissement n'est encore enregistré sur la plateforme."
          action={creer}
        />
      );
    }

    return (
      <div className="flex flex-col">
        {tenants.map((tenant) => (
          <LigneEtablissement
            key={tenant.id}
            tenant={tenant}
            onMiseAJour={mettreAJour}
            onSessionExpiree={() => setEtat("expiree")}
          />
        ))}
      </div>
    );
  }

  return (
    <>
      <EntetePage
        titre="Établissements de la plateforme"
        precision={nombre > 0 ? `${nombre} au total` : undefined}
        actions={nombre > 0 ? creer : null}
      />
      {contenu()}
    </>
  );
}
