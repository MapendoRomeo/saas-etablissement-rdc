"use client";

/**
 * Journal de la plateforme (FR-AUD-005) : ce que ses administrateurs et ses échéances ont
 * fait, toutes écoles réunies. Ce qu'une école fait chez elle n'y figure pas.
 */

import * as React from "react";
import { CircleAlert, CircleSlash } from "lucide-react";
import { DateField } from "@/components/patterns/date-field";
import { EmptyState } from "@/components/patterns/empty-state";
import { FormField } from "@/components/patterns/form-field";
import {
  MenuFiltre,
  TableauListe,
  useListe,
  type FiltreListe,
} from "@/components/patterns/liste";
import { CorpsPage, EntetePage, ListeDefinitions } from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import type { EtablissementResume } from "@/features/abonnements/types";
import {
  ACTIONS_AUDIT,
  RESULTATS_AUDIT,
  libelleActionAudit,
  libelleRessourceAudit,
  libelleResultatAudit,
} from "@/features/audit/actions-audit";
import {
  CHEMIN_COMPTES,
  CHEMIN_ECOLES,
  CHEMIN_JOURNAL,
  type ActePlateforme,
  type ComptePlateforme,
} from "@/features/plateforme/donnees";
import { FiltrePose } from "@/features/plateforme/filtre-pose";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDateHeure } from "@/lib/format";

/** Les actes que l'API rend ici, comme `saas_journal` les choisit. */
const FAMILLES = [
  "subscription",
  "saas_invoice",
  "saas_rate",
  "saas_expense",
  "saas_report",
  "saas_settings",
  "saas_message",
  "support",
];
const AUTRES_ACTIONS = new Set([
  "tenant.provisioned",
  "tenant.activated",
  "tenant.suspended",
  "tenant.reactivated",
  "tenant.archived",
  "tenant.application_accepted",
  "tenant.application_refused",
  "tenant.application_held",
  "iam.platform_access_granted",
  "iam.platform_access_revoked",
  "iam.mfa_replacement_authorized",
  // Seulement celle du premier administrateur d'une école.
  "iam.invitation_created",
]);

const enOptions = (choix: readonly { code: string; libelle: string }[]) =>
  choix.map(({ code, libelle }) => ({ valeur: code, libelle }));

export const ACTIONS_PLATEFORME = ACTIONS_AUDIT.filter(
  ({ code }) =>
    AUTRES_ACTIONS.has(code) || FAMILLES.includes(code.split(".")[0] ?? ""),
);

const RESSOURCES = [
  "tenant",
  "school_application",
  "saas_plan",
  "saas_subscription",
  "saas_invoice",
  "saas_exchange_rate",
  "saas_expense",
  "saas_report",
  "saas_settings",
  "saas_message",
  "support_access",
  "user",
];

const FILTRES: readonly FiltreListe[] = [
  { cle: "action", libelle: "Action", options: enOptions(ACTIONS_PLATEFORME) },
  { cle: "result", libelle: "Résultat", options: enOptions(RESULTATS_AUDIT) },
  {
    cle: "resource_type",
    libelle: "Objet",
    options: RESSOURCES.map((code) => ({
      valeur: code,
      libelle: libelleRessourceAudit(code),
    })),
  },
];

function motifDe({ metadata, after_data: apres }: ActePlateforme): string | null {
  const motif = metadata.reason ?? apres?.reason;
  return typeof motif === "string" && motif !== "" ? motif : null;
}

/** « Succès » s'écrit simplement ; un refus ou un échec se voit. */
function Resultat({ acte }: { acte: ActePlateforme }) {
  const libelle = libelleResultatAudit(acte.result);
  if (acte.result === "success") return <Statut>{libelle}</Statut>;
  return acte.result === "refused" ? (
    <Statut ton="warning" icone={CircleSlash}>
      {libelle}
    </Statut>
  ) : (
    <Statut ton="danger" icone={CircleAlert}>
      {libelle}
    </Statut>
  );
}

const auteurDe = (acte: ActePlateforme) =>
  acte.actor_email ?? (acte.actor_user_id ? "Compte inconnu" : "Automatique");

function Donnees({ titre, valeurs }: { titre: string; valeurs: Record<string, unknown> | null }) {
  if (!valeurs || Object.keys(valeurs).length === 0) return null;
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <h3 className="text-small font-semibold">{titre}</h3>
      <pre className="max-h-64 overflow-auto rounded-md bg-structure p-3 font-mono text-micro break-all whitespace-pre-wrap text-texte-1">
        {JSON.stringify(valeurs, null, 2)}
      </pre>
    </div>
  );
}

function Detail({
  acte,
  surElement,
}: {
  acte: ActePlateforme;
  surElement: (id: string) => void;
}) {
  return (
    <div className="flex flex-col gap-6">
      <ListeDefinitions
        elements={[
          { libelle: "Date", valeur: formatDateHeure(acte.created_at) },
          { libelle: "Fait par", valeur: auteurDe(acte) },
          { libelle: "École", valeur: acte.tenant?.name ?? "Aucune" },
          { libelle: "Motif", valeur: motifDe(acte) ?? "Aucun" },
          { libelle: "Résultat", valeur: <Resultat acte={acte} /> },
          { libelle: "Objet", valeur: libelleRessourceAudit(acte.resource_type) },
          {
            libelle: "Appareil",
            valeur:
              [acte.device, acte.ip_address].filter(Boolean).join(", ") || "Inconnu",
          },
          { libelle: "Référence", valeur: acte.request_id ?? "Aucune" },
        ]}
      />
      <Donnees titre="Valeurs avant" valeurs={acte.before_data} />
      <Donnees titre="Valeurs après" valeurs={acte.after_data} />
      <Donnees titre="Précisions" valeurs={acte.metadata} />
      {acte.resource_id ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => surElement(acte.resource_id!)}
        >
          Voir tout ce qui concerne cet objet
        </Button>
      ) : null}
    </div>
  );
}

export function EcranJournal() {
  const [ouvert, setOuvert] = React.useState<ActePlateforme | null>(null);
  const liste = useListe<ActePlateforme>(CHEMIN_JOURNAL, {
    filtres: [
      "action",
      "result",
      "resource_type",
      "actor_user_id",
      "target_user_id",
      "tenant_id",
      "resource_id",
      "from",
      "to",
    ],
  });
  const { modifier, valeurs } = liste;
  const comptes = useLecture<PageApi<ComptePlateforme>>(CHEMIN_COMPTES, {
    parametres: { page_size: 100 },
  });
  const ecoleVisee = useLecture<{ name: string }>(
    valeurs.tenant_id ? `${CHEMIN_ECOLES}/${valeurs.tenant_id}` : null,
  );
  const auteurs: FiltreListe = {
    cle: "actor_user_id",
    libelle: "Fait par",
    options: (comptes.data?.items ?? []).map(({ user_id, email }) => ({
      valeur: user_id,
      libelle: email,
    })),
  };
  return (
    <CorpsPage>
      <EntetePage
        titre="Journal de la plateforme"
        contexte="En lecture seule. Ce qu'une école fait chez elle reste dans son propre journal."
      />
      <div className="flex flex-col gap-4">
        <div className="grid grid-cols-2 gap-4 lg:grid-cols-[minmax(0,2fr)_repeat(2,minmax(0,1fr))]">
          <FormField id="journal-ecole" label="École" className="col-span-2 lg:col-span-1">
            {(controle) => (
              <SelecteurRecherche<EtablissementResume>
                {...controle}
                key={valeurs.tenant_id}
                chemin={CHEMIN_ECOLES}
                cleDe={(ecole) => ecole.id}
                libelleDe={(ecole) => ecole.name}
                detailDe={(ecole) => ecole.code}
                valeur={null}
                surChangement={(ecole) => modifier({ tenant_id: ecole?.id ?? null })}
                invite="Toutes les écoles"
                aucun="Aucune école de ce nom."
              />
            )}
          </FormField>
          <FormField id="journal-du" label="Du">
            <DateField
              value={valeurs.from}
              max={valeurs.to || undefined}
              onChange={(evenement) => modifier({ from: evenement.target.value || null })}
            />
          </FormField>
          <FormField id="journal-au" label="Au">
            <DateField
              value={valeurs.to}
              min={valeurs.from || undefined}
              onChange={(evenement) => modifier({ to: evenement.target.value || null })}
            />
          </FormField>
        </div>
        {valeurs.tenant_id ? (
          <FiltrePose
            libelle="École"
            valeur={ecoleVisee.data?.name ?? "celle choisie"}
            surRetrait={() => modifier({ tenant_id: null })}
          />
        ) : null}
        {valeurs.target_user_id ? (
          <FiltrePose
            libelle="Personne concernée"
            valeur={
              comptes.data?.items.find(({ user_id }) => user_id === valeurs.target_user_id)
                ?.email ?? "celle choisie"
            }
            surRetrait={() => modifier({ target_user_id: null })}
          />
        ) : null}
        {valeurs.resource_id ? (
          <FiltrePose
            libelle="Un seul objet"
            valeur={
              liste.lecture.data?.items[0]
                ? libelleRessourceAudit(liste.lecture.data.items[0].resource_type)
                : "celui choisi"
            }
            surRetrait={() => modifier({ resource_id: null })}
          />
        ) : null}
      </div>
      <TableauListe
        liste={liste}
        legende="Actes de la plateforme"
        entite={{ singulier: "acte", pluriel: "actes" }}
        filtres={FILTRES}
        commandes={
          <MenuFiltre
            filtre={auteurs}
            valeur={valeurs.actor_user_id ?? ""}
            surChangement={(id) => modifier({ actor_user_id: id })}
          />
        }
        cle={(acte) => acte.id}
        colonnes={[
          {
            cle: "action",
            titre: "Action",
            rendu: (acte) => (
              <button
                type="button"
                onClick={() => setOuvert(acte)}
                className="text-left font-medium hover:underline"
              >
                {libelleActionAudit(acte.action)}
              </button>
            ),
          },
          {
            cle: "tenant",
            titre: "École",
            rendu: (acte) => acte.tenant?.name ?? "—",
          },
          {
            cle: "motif",
            titre: "Motif",
            mobile: "precision",
            rendu: (acte) => motifDe(acte) ?? "—",
          },
          { cle: "actor", titre: "Fait par", mobile: "precision", rendu: auteurDe },
          {
            cle: "result",
            titre: "Résultat",
            mobile: "precision",
            rendu: (acte) => <Resultat acte={acte} />,
          },
          {
            cle: "created_at",
            titre: "Date",
            mobile: "valeur",
            rendu: (acte) => formatDateHeure(acte.created_at),
          },
        ]}
        vide={<EmptyState title="Aucun acte n'est encore inscrit au journal." />}
      />
      <Sheet open={ouvert !== null} onOpenChange={(v) => !v && setOuvert(null)}>
        <SheetContent titre={ouvert ? libelleActionAudit(ouvert.action) : ""}>
          {ouvert ? (
            <Detail
              acte={ouvert}
              surElement={(id) => {
                setOuvert(null);
                liste.effacer();
                modifier({ resource_id: id });
              }}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
