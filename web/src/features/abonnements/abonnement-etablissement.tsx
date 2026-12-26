"use client";

/**
 * Abonnement vu par l'établissement : offre, modules, factures, et décision
 * sur les accès du support à ses données (US-05-06).
 */

import * as React from "react";
import { Check, Lock } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { BoutonPdf } from "@/features/abonnements/bouton-pdf";
import { Conditions } from "@/features/abonnements/conditions";
import { DetailFacture } from "@/features/abonnements/detail-facture";
import { COLONNES_FACTURE } from "@/features/abonnements/factures";
import { motifRequis } from "@/features/abonnements/fiche-abonnement";
import { StatutAcces, repereAcces } from "@/features/abonnements/support";
import {
  STATUTS_ABONNEMENT,
  formatDuree,
  type Abonnement,
  type AccesSupport,
  type FactureComplete,
  type ModuleCatalogue,
} from "@/features/abonnements/types";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure } from "@/lib/format";
import { usePermissions } from "@/lib/session";

type AbonnementEcole = Abonnement & {
  module_details: (ModuleCatalogue & { included: boolean })[];
};

const CHEMIN = "/subscriptions";

function AlerteEcole({ abonnement }: { abonnement: AbonnementEcole }) {
  if (abonnement.status === "past_due" && abonnement.grace_until) {
    return (
      <Alerte
        ton="attention"
        titre={`Un règlement est en retard. Sans lui, l'accès de l'établissement sera suspendu après le ${formatDate(abonnement.grace_until)}.`}
      >
        Vos données restent conservées dans tous les cas.
      </Alerte>
    );
  }
  if (abonnement.cancellation_requested_at && !abonnement.ended_at) {
    return (
      <Alerte
        titre={`L'abonnement prend fin le ${formatDate(abonnement.current_period_end)}.`}
      />
    );
  }
  return null;
}

/** Ce que l'offre ouvre : un module ouvert est plein, un module fermé hachuré. */
function Modules({ abonnement }: { abonnement: AbonnementEcole }) {
  const modules = [...abonnement.module_details].sort(
    (a, b) => Number(b.included) - Number(a.included),
  );
  const ouverts = modules.filter(({ included }) => included).length;
  return (
    <SectionPage
      titre="Ce que l'offre ouvre"
      aide={`${ouverts} modules inclus sur ${modules.length}`}
    >
      <ul className="grid gap-x-8 md:grid-cols-2 xl:grid-cols-3">
        {modules.map((module) => (
          <li
            key={module.code}
            className="flex min-h-16 items-center gap-3 border-b border-separateur py-3"
          >
            <span
              className={
                module.included
                  ? "inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-menthe text-encre-menthe"
                  : "relative inline-flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-full bg-brume text-encre-brume"
              }
            >
              {module.included ? (
                <Check aria-hidden="true" strokeWidth={2} className="size-4.5" />
              ) : (
                <>
                  <span
                    aria-hidden="true"
                    className="hachure absolute inset-0 opacity-30"
                  />
                  <Lock
                    aria-hidden="true"
                    strokeWidth={1.9}
                    className="relative size-4"
                  />
                </>
              )}
            </span>
            <span className="flex min-w-0 flex-col">
              <span className="text-small font-semibold">
                {module.name}
                {module.included ? null : (
                  <span className="font-normal text-texte-2">
                    {" "}
                    hors de l&apos;offre
                  </span>
                )}
              </span>
              <span className="text-caption text-texte-2">
                {module.description}
              </span>
            </span>
          </li>
        ))}
      </ul>
    </SectionPage>
  );
}

function Factures() {
  const [ouverte, setOuverte] = React.useState<FactureComplete | null>(null);
  const liste = useListe<FactureComplete>(`${CHEMIN}/invoices`);
  return (
    <SectionPage titre="Factures">
      <TableauListe
        liste={liste}
        legende="Factures de l'abonnement"
        entite={{ singulier: "facture", pluriel: "factures" }}
        cle={(facture) => facture.id}
        colonnes={COLONNES_FACTURE}
        actions={(facture) => (
          <Button
            variant="ghost"
            aria-label={`Voir la facture ${facture.number}`}
            onClick={() => setOuverte(facture)}
          >
            Voir
          </Button>
        )}
        vide={
          <p className="text-small text-texte-2">
            Aucune facture n&apos;a été émise.
          </p>
        }
      />
      <Sheet
        open={ouverte !== null}
        onOpenChange={(ouvert) => !ouvert && setOuverte(null)}
      >
        <SheetContent titre={`Facture ${ouverte?.number ?? ""}`}>
          {ouverte ? (
            <div className="flex flex-col gap-8">
              <DetailFacture
                facture={ouverte}
                racine={CHEMIN}
                commandes={
                  <BoutonPdf
                    chemin={`${CHEMIN}/invoices/${ouverte.id}/pdf`}
                    nomFichier={`facture-${ouverte.number}.pdf`}
                    libelle="Télécharger la facture"
                  />
                }
              />
            </div>
          ) : null}
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}

type ActionAcces = { acces: AccesSupport; decision: "refuse" | "revoke" };

const schemaMotif = z.object({ note: motifRequis });

function FormulaireMotif({
  action: { acces, decision },
  surFin,
}: {
  action: ActionAcces;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaMotif,
    valeurs: { note: "" },
  });
  const decider = useEcriture<z.output<typeof schemaMotif>, AccesSupport>({
    chemin: `${CHEMIN}/support/${acces.id}/${decision}`,
    invalide: [`${CHEMIN}/support`],
    succes: decision === "refuse" ? "Demande refusée." : "Accès révoqué.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={decider.mutateAsync}>
      <p className="text-small text-texte-2">
        {decision === "refuse"
          ? "Le support ne consultera rien. Il pourra faire une nouvelle demande."
          : "L'accès s'arrête aussitôt. Une nouvelle demande sera nécessaire."}
      </p>
      <ChampZoneTexte
        nom="note"
        libelle="Motif"
        lignes={3}
        aide="Transmis au support."
      />
      <ActionsFormulaire
        libelle={decision === "refuse" ? "Refuser la demande" : "Révoquer l'accès"}
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function AccesDuSupport() {
  const { peut } = usePermissions();
  const decide = peut("tenant.settings.update");
  // Une demande peut arriver pendant que l'écran est ouvert.
  const lecture = useLecture<{ items: AccesSupport[]; limit: number }>(
    `${CHEMIN}/support`,
    { intervalle: 60_000 },
  );
  const [aAutoriser, setAAutoriser] = React.useState<AccesSupport | null>(null);
  const [action, setAction] = React.useState<ActionAcces | null>(null);
  const autoriser = useEcriture<AccesSupport, AccesSupport>({
    chemin: (acces) => `${CHEMIN}/support/${acces.id}/approve`,
    corps: () => ({ note: null }),
    invalide: [`${CHEMIN}/support`],
    succes: (acces) =>
      acces.expires_at
        ? `Accès autorisé jusqu'au ${formatDateHeure(acces.expires_at)}.`
        : "Accès autorisé.",
    apresSucces: () => setAAutoriser(null),
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "support.access.approve",
    "Le support pourra consulter votre établissement pendant la durée demandée.",
  );
  return (
    <SectionPage
      titre="Accès du support"
      aide="Le support de la plateforme ne voit rien sans votre autorisation. Chaque consultation est inscrite dans votre journal d'audit."
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les accès du support n'ont pas pu être chargés."
        estVide={({ items }) => items.length === 0}
        vide={
          <p className="text-small text-texte-2">
            Le support n&apos;a jamais demandé d&apos;accès.
          </p>
        }
      >
        {({ items, limit }) => {
          const demandes = items.filter(({ status }) => status === "requested");
          const acces = items.filter(({ status }) => status !== "requested");
          return (
          <>
            {demandes.map((acces) => (
                <Alerte
                  key={acces.id}
                  ton="attention"
                  titre={`Demande d'accès de ${formatDuree(acces.duration_minutes)}, ticket ${acces.ticket}`}
                  action={
                    decide ? (
                      <div className="flex flex-wrap gap-2">
                        <Button
                          variant="secondary"
                          onClick={() =>
                            setAction({ acces, decision: "refuse" })
                          }
                        >
                          Refuser
                        </Button>
                        <Button onClick={() => setAAutoriser(acces)}>
                          Autoriser
                        </Button>
                      </div>
                    ) : undefined
                  }
                >
                  <p>{acces.reason}</p>
                  <p>
                    Demandé par {acces.agent.label}, le{" "}
                    {formatDateHeure(acces.requested_at)}.
                    {decide ? "" : " Seule la direction peut décider."}
                  </p>
                </Alerte>
              ))}
            {acces.length > 0 ? (
            <Tableau
              legende="Accès du support à vos données"
              lignes={acces}
              cle={(acces) => acces.id}
              colonnes={[
                {
                  cle: "ticket",
                  titre: "Ticket",
                  rendu: (acces) => (
                    <span className="font-semibold text-texte-1">
                      {acces.ticket}
                    </span>
                  ),
                },
                {
                  cle: "agent",
                  titre: "Agent",
                  rendu: (acces) => acces.agent.label,
                },
                {
                  cle: "use_count",
                  titre: "Consultations",
                  alignement: "droite",
                  rendu: (acces) => acces.use_count,
                  mobile: "masquee",
                },
                { cle: "repere", titre: "Date", rendu: repereAcces },
                {
                  cle: "status",
                  titre: "Statut",
                  mobile: "valeur",
                  rendu: (acces) => <StatutAcces acces={acces} />,
                },
              ]}
              actions={(acces) =>
                decide && acces.status === "active" ? (
                  <Button
                    variant="danger"
                    onClick={() => setAction({ acces, decision: "revoke" })}
                  >
                    Révoquer
                  </Button>
                ) : null
              }
            />
            ) : null}
            {items.length >= limit ? (
              <p className="text-small text-texte-2">
                Seules les {limit} dernières demandes sont affichées. Votre
                journal d&apos;audit les garde toutes.
              </p>
            ) : null}
          </>
          );
        }}
      </EtatLecture>
      <ConfirmDialog
        open={aAutoriser !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setAAutoriser(null);
        }}
        title="Autoriser l'accès du support ?"
        description={
          aAutoriser
            ? `${aAutoriser.agent.label} pourra consulter le diagnostic de votre établissement pendant ${formatDuree(aAutoriser.duration_minutes)}, en lecture seule : configuration, volumes et dernières opérations, sans nom d'élève, note ni montant. Vous pourrez révoquer cet accès à tout moment.`
            : ""
        }
        confirmLabel="Autoriser l'accès"
        loading={autoriser.isPending}
        // La demande d'identité a son propre dialogue : ce n'est pas un échec.
        error={
          autoriser.error?.code === "STEP_UP_REQUIRED"
            ? undefined
            : autoriser.error?.message
        }
        onConfirm={() => {
          if (!aAutoriser) return;
          // L'échec s'affiche déjà dans le dialogue.
          executer(() => autoriser.mutateAsync(aAutoriser)).catch(() => {});
        }}
      />
      {dialogue}
      <Sheet
        open={action !== null}
        onOpenChange={(ouvert) => !ouvert && setAction(null)}
      >
        <SheetContent
          titre={
            action?.decision === "revoke"
              ? "Révoquer l'accès"
              : "Refuser la demande"
          }
          description={action ? `Ticket ${action.acces.ticket}` : undefined}
        >
          {action ? (
            <FormulaireMotif action={action} surFin={() => setAction(null)} />
          ) : null}
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}

export function AbonnementEtablissement() {
  const lecture = useLecture<{
    subscription: AbonnementEcole | null;
    /** Où écrire à la plateforme ; absent si elle n'a rien réglé. */
    support_email: string | null;
  }>(`${CHEMIN}/current`);
  const contact = lecture.data?.support_email;
  const abonnement = lecture.data?.subscription;
  const apparence = abonnement && STATUTS_ABONNEMENT[abonnement.status];
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Abonnement"
        // L'offre est nommée juste dessous : ici, seulement l'état.
        precision={apparence?.ton ? undefined : apparence?.libelle.toLowerCase()}
        contexte={
          apparence?.ton && apparence.icone ? (
            <StatusBadge tone={apparence.ton} icon={apparence.icone}>
              {apparence.libelle}
            </StatusBadge>
          ) : null
        }
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="L'abonnement n'a pas pu être chargé."
      >
        {({ subscription }) =>
          subscription ? (
            <>
              <AlerteEcole abonnement={subscription} />
              <Conditions abonnement={subscription} />
              <Modules abonnement={subscription} />
            </>
          ) : (
            <Alerte titre="Aucun abonnement n'est enregistré pour votre établissement.">
              Tous les modules sont ouverts. La plateforme vous contactera pour
              choisir une offre.
            </Alerte>
          )
        }
      </EtatLecture>
      <Factures />
      {contact ? (
        <p className="text-small text-texte-2">
          Une question sur l&apos;abonnement ou sur une facture ? Écrivez à{" "}
          <a
            href={`mailto:${contact}`}
            className="font-semibold break-all text-action underline-offset-4 hover:underline"
          >
            {contact}
          </a>
          .
        </p>
      ) : null}
      <AccesDuSupport />
    </CorpsPage>
  );
}
