"use client";

/** Fiche d'une facture : lignes, échéances, encaissements, émission, annulation. */

import * as React from "react";
import { Ban, Banknote, Clock3, FileDown, ListFilter, Send } from "lucide-react";
import Link from "next/link";
import { toast } from "sonner";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { APLATS } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { telecharger } from "@/lib/api/client";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  formatDate,
  formatDecimal,
  formatMontant,
} from "@/lib/format";
import { pageExiste } from "@/lib/navigation/plan";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { EtiquetteFacture, formatTaux } from "@/features/finance/affichage";
import {
  CAPSULE,
  ENCRE_DEVISE,
  MontantGeant,
  aplatDevise,
} from "@/features/finance/montants";
import type {
  EcheanceFacture,
  FactureDetaillee,
  LigneFacture,
} from "@/features/finance/types";

/** Une écriture sur une facture change aussi les soldes et la synthèse. */
const A_RELIRE = ["/finance/invoices", "/finance/balances", "/finance/discounts"];

function EtatEcheance({
  echeance,
  exigible,
}: {
  echeance: EcheanceFacture;
  exigible: boolean;
}) {
  if (echeance.overdue) {
    return (
      <Statut ton="warning" icone={Clock3}>
        En retard
      </Statut>
    );
  }
  if (!exigible) return <Statut>—</Statut>;
  if (echeance.paid_minor === echeance.amount_minor) {
    return <Statut>Réglée</Statut>;
  }
  return <Statut>À venir</Statut>;
}

/** Remises déduites d'une ligne, avec leur motif. */
function RemisesLigne({
  ligne,
  facture,
}: {
  ligne: LigneFacture;
  facture: FactureDetaillee;
}) {
  if (ligne.discounts.length === 0) return null;
  return (
    <span className="flex flex-col text-caption text-texte-2">
      {ligne.discounts.map((remise) => (
        <span key={remise.discount_id}>
          Remise
          {remise.percentage ? ` de ${formatDecimal(remise.percentage)} %` : ""}{" "}
          : {formatMontant(-remise.amount_minor, facture.currency)} (
          {remise.reason})
        </span>
      ))}
    </span>
  );
}

function Lignes({ facture }: { facture: FactureDetaillee }) {
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const avecRemise = facture.discount_minor > 0;
  return (
    <SectionPage titre="Frais facturés">
      <Tableau
        legende="Lignes de la facture"
        lignes={facture.lines}
        cle={(ligne) => ligne.id}
        colonnes={[
          {
            cle: "description",
            titre: "Désignation",
            rendu: (ligne) => (
              <span className="flex flex-col">
                <span>{ligne.description}</span>
                <RemisesLigne ligne={ligne} facture={facture} />
              </span>
            ),
          },
          ...(avecRemise
            ? [
                {
                  cle: "gross",
                  titre: "Montant",
                  alignement: "droite" as const,
                  mobile: "masquee" as const,
                  rendu: (ligne: LigneFacture) =>
                    montant(ligne.unit_amount_minor * ligne.quantity),
                },
                {
                  cle: "discount",
                  titre: "Remise",
                  alignement: "droite" as const,
                  mobile: "masquee" as const,
                  rendu: (ligne: LigneFacture) =>
                    ligne.discount_minor > 0
                      ? montant(-ligne.discount_minor)
                      : "",
                },
              ]
            : []),
          {
            cle: "total",
            titre: avecRemise ? "Net" : "Montant",
            alignement: "droite",
            mobile: "valeur",
            rendu: (ligne) => montant(ligne.total_minor),
          },
        ]}
        total={{
          libelle: "Total",
          cellules: {
            gross: montant(facture.subtotal_minor),
            discount: montant(-facture.discount_minor),
            total: montant(facture.total_minor),
          },
        }}
      />
      <p className="flex justify-between text-small font-semibold tabular md:hidden">
        <span>Total</span>
        <span>{montant(facture.total_minor)}</span>
      </p>
    </SectionPage>
  );
}

/**
 * Échéancier en frise : une case par échéance, large comme son montant, pleine
 * pour ce qui est réglé. C'est un tableau pour qui l'écoute.
 */
function Echeances({ facture }: { facture: FactureDetaillee }) {
  if (facture.installments.length === 0) return null;
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const exigible = !["draft", "void"].includes(facture.status);
  return (
    <SectionPage titre="Échéancier">
      <div
        role="table"
        aria-label="Échéances de la facture"
        className="flex flex-col gap-5 md:flex-row md:gap-2"
      >
        <div role="row" className="sr-only">
          <span role="columnheader">Réglé</span>
          <span role="columnheader">Échéance</span>
          <span role="columnheader">Au plus tard le</span>
          <span role="columnheader">Montant</span>
          <span role="columnheader">État</span>
        </div>
        {facture.installments.map((echeance) => (
          <div
            key={echeance.sequence}
            role="row"
            className="grid min-w-0 grid-cols-[minmax(0,1fr)_auto] gap-x-3 gap-y-0.5 md:min-w-32 md:basis-0 md:grid-cols-1 md:pr-3"
            style={{ flexGrow: echeance.amount_minor }}
          >
            <span role="cell" className="col-span-full pb-2">
              <Avancement
                fait={exigible ? echeance.paid_minor : 0}
                total={echeance.amount_minor}
                libelle={`${montant(echeance.paid_minor)} réglés sur ${montant(echeance.amount_minor)}`}
                className={cn(
                  "h-5",
                  exigible ? ENCRE_DEVISE[facture.currency] : "text-texte-3",
                )}
              />
            </span>
            <span
              role="cell"
              className="min-w-0 text-small font-semibold break-words"
            >
              {echeance.label}
            </span>
            <span
              role="cell"
              className="text-caption text-texte-2 max-md:col-start-1 max-md:row-start-3"
            >
              {formatDate(echeance.due_date)}
            </span>
            <span
              role="cell"
              className="text-small font-semibold tabular max-md:col-start-2 max-md:row-start-2 max-md:text-right md:pt-1"
            >
              {montant(echeance.amount_minor)}
            </span>
            <span
              role="cell"
              className="text-caption max-md:col-start-2 max-md:row-start-3 max-md:justify-self-end"
            >
              <EtatEcheance echeance={echeance} exigible={exigible} />
            </span>
          </div>
        ))}
      </div>
    </SectionPage>
  );
}

/** Ce qui reste dû, en grand : la réponse que la famille vient chercher. */
function ResteAPayer({ facture }: { facture: FactureDetaillee }) {
  const id = React.useId();
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const annulee = facture.status === "void";
  // L'échéance dépassée est déjà dite par « en retard » : ici, la suivante.
  const prochaine = facture.installments.find(
    (echeance) =>
      echeance.due_date >= aujourdhui() &&
      echeance.paid_minor < echeance.amount_minor,
  )?.due_date;
  return (
    <section
      aria-labelledby={id}
      className={cn(
        "flex min-w-0 flex-col gap-6 rounded-xl p-6 md:p-8",
        annulee ? APLATS.brume : aplatDevise(facture.currency),
      )}
    >
      <h2 id={id} className="text-small font-semibold">
        Reste à payer
      </h2>
      {annulee ? (
        <p className="text-title font-semibold">Rien, facture annulée</p>
      ) : (
        <>
          <MontantGeant mineur={facture.balance_minor} devise={facture.currency} />
          <div className="flex flex-col gap-2">
            <Avancement
              fait={facture.paid_minor}
              total={facture.total_minor}
              libelle={`${montant(facture.paid_minor)} réglés sur ${montant(facture.total_minor)}`}
              className="h-4"
            />
            <p className="flex flex-wrap justify-between gap-x-4 text-caption tabular">
              <span>Déjà réglé : {montant(facture.paid_minor)}</span>
              <span>Total : {montant(facture.total_minor)}</span>
            </p>
          </div>
          {facture.overdue || prochaine ? (
            <div className="flex flex-wrap gap-2">
              {facture.overdue ? (
                <span className={CAPSULE}>
                  <Clock3 aria-hidden="true" className="size-4 text-alerte" />
                  {montant(facture.overdue_minor)} en retard
                </span>
              ) : null}
              {prochaine ? (
                <span className={CAPSULE}>
                  Prochaine échéance le {formatDate(prochaine)}
                </span>
              ) : null}
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}

function Encaissements({ facture }: { facture: FactureDetaillee }) {
  if (facture.payments.length === 0) return null;
  return (
    <SectionPage titre="Encaissements">
      <Tableau
        legende="Encaissements affectés à la facture"
        lignes={facture.payments}
        cle={(paiement) =>
          `${paiement.payment_id}-${paiement.amount_invoice_minor}`
        }
        href={
          pageExiste("/finances/paiements")
            ? (paiement) => `/finances/paiements/${paiement.payment_id}`
            : undefined
        }
        colonnes={[
          {
            cle: "number",
            titre: "Paiement",
            rendu: (paiement) => paiement.number,
          },
          {
            cle: "paid_at",
            titre: "Date",
            rendu: (paiement) => formatDate(paiement.paid_at),
          },
          {
            cle: "method",
            titre: "Mode",
            rendu: (paiement) => paiement.method,
          },
          {
            cle: "received",
            titre: "Reçu",
            alignement: "droite",
            mobile: "masquee",
            // Devise d'origine et taux restent visibles après conversion.
            rendu: (paiement) => (
              <span className="flex flex-col items-end">
                {formatMontant(paiement.amount_payment_minor, paiement.currency)}
                {paiement.exchange_rate ? (
                  <span className="text-caption text-texte-2">
                    au taux de {formatTaux(paiement.exchange_rate)}
                  </span>
                ) : null}
              </span>
            ),
          },
          {
            cle: "applied",
            titre: "Affecté",
            alignement: "droite",
            mobile: "valeur",
            rendu: (paiement) =>
              paiement.reversed_at ? (
                <span className="text-texte-2">
                  Annulé le {formatDate(paiement.reversed_at)}
                </span>
              ) : (
                formatMontant(paiement.amount_invoice_minor, facture.currency)
              ),
          },
        ]}
      />
    </SectionPage>
  );
}

const schemaAnnulation = z.object({
  reason: z
    .string()
    .trim()
    .min(5, "Expliquez l'annulation en quelques mots.")
    .max(500, "500 caractères au maximum."),
});

function DialogueAnnulation({
  facture,
  ouvert,
  surFermeture,
}: {
  facture: FactureDetaillee;
  ouvert: boolean;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaAnnulation,
    valeurs: { reason: "" },
  });
  const annuler = useEcriture<{ reason: string }, FactureDetaillee>({
    chemin: `/finance/invoices/${facture.id}/void`,
    invalide: A_RELIRE,
    succes: "Facture annulée.",
    apresSucces: surFermeture,
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "invoice.void",
    "L'annulation d'une facture demande de confirmer votre identité.",
  );
  return (
    <Dialog open={ouvert} onOpenChange={(etat) => !etat && surFermeture()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Annuler cette facture ?</DialogTitle>
          <DialogDescription>
            {facture.number
              ? `Le numéro ${facture.number} reste attribué. `
              : ""}
            Les frais pourront être facturés de nouveau à{" "}
            {facture.student.display_name}. Cette annulation est définitive.
          </DialogDescription>
        </DialogHeader>
        <Formulaire
          formulaire={formulaire}
          surEnvoi={(saisie) => executer(() => annuler.mutateAsync(saisie))}
        >
          <ChampZoneTexte
            nom="reason"
            libelle="Motif de l'annulation"
            lignes={3}
            maxLength={500}
          />
          <ActionsFormulaire
            libelle="Annuler la facture"
            libelleEnCours="Annulation…"
          >
            <Button variant="secondary" onClick={surFermeture}>
              Garder la facture
            </Button>
          </ActionsFormulaire>
        </Formulaire>
        {dialogue}
      </DialogContent>
    </Dialog>
  );
}

function BoutonPdf({ facture }: { facture: FactureDetaillee }) {
  const [enCours, setEnCours] = React.useState(false);
  async function ouvrir() {
    setEnCours(true);
    const nom = `facture-${facture.number ?? "brouillon"}.pdf`;
    const resultat = await telecharger(
      `/finance/invoices/${facture.id}/pdf`,
      nom,
    );
    setEnCours(false);
    if (!resultat.ok) {
      toast.error("La facture n'a pas pu être téléchargée.", {
        description: resultat.message,
      });
    }
  }
  return (
    <Button
      variant="secondary"
      loading={enCours}
      loadingText="Préparation…"
      onClick={() => void ouvrir()}
    >
      <FileDown aria-hidden="true" className="size-4.5" />
      Télécharger
    </Button>
  );
}

function Contenu({ facture }: { facture: FactureDetaillee }) {
  const { peut } = usePermissions();
  const [emission, setEmission] = React.useState(false);
  const [annulation, setAnnulation] = React.useState(false);
  const emettre = useEcriture<void, FactureDetaillee>({
    chemin: `/finance/invoices/${facture.id}/issue`,
    corps: () => ({}),
    invalide: A_RELIRE,
    succes: (emise) => `Facture ${emise.number} émise.`,
    apresSucces: () => setEmission(false),
  });
  const brouillon = facture.status === "draft";
  const encaissable =
    ["issued", "partially_paid"].includes(facture.status) &&
    peut("payment.create") &&
    pageExiste("/finances/paiements/nouveau");
  const annulable =
    peut("invoice.void") &&
    facture.status !== "void" &&
    facture.paid_minor === 0;
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);

  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre={facture.number ? `Facture ${facture.number}` : "Facture"}
        avant={<Initiales nom={facture.student.display_name} taille="lg" />}
        contexte={[
          facture.student.display_name,
          facture.class.display_name,
          <EtiquetteFacture key="etat" facture={facture} />,
        ]}
        actions={
          <>
            {brouillon && peut("invoice.update") ? (
              <Button
                onClick={() => {
                  emettre.reset();
                  setEmission(true);
                }}
              >
                <Send aria-hidden="true" className="size-4.5" />
                Émettre la facture
              </Button>
            ) : null}
            {encaissable ? (
              <Button asChild>
                <Link
                  href={`/finances/paiements/nouveau?eleve=${facture.student.id}`}
                >
                  <Banknote aria-hidden="true" className="size-4.5" />
                  Encaisser
                </Link>
              </Button>
            ) : null}
            <BoutonPdf facture={facture} />
            <MenuActions
              libelle="Autres actions sur la facture"
              contour
              actions={[
                {
                  libelle: "Voir les factures de l'élève",
                  icone: ListFilter,
                  href: `/finances/factures?q=${encodeURIComponent(facture.student.matricule)}`,
                },
                annulable && {
                  libelle: "Annuler la facture",
                  icone: Ban,
                  destructive: true,
                  surChoix: () => setAnnulation(true),
                },
              ]}
            />
          </>
        }
      />

      {facture.status === "void" ? (
        <Alerte
          titre={`Facture annulée${facture.voided_at ? ` le ${formatDate(facture.voided_at)}` : ""}${facture.voided_by ? ` par ${facture.voided_by.label}` : ""}`}
        >
          Motif : {facture.void_reason}
        </Alerte>
      ) : null}
      {facture.status === "paid" && facture.total_minor === 0 ? (
        <Alerte titre="Exonération totale">
          Les remises couvrent tous les frais : aucune somme n&apos;est due.
        </Alerte>
      ) : null}

      <div className="grid items-start gap-x-8 gap-y-9 xl:grid-cols-[minmax(0,1fr)_340px]">
        <ResteAPayer facture={facture} />
        <ListeDefinitions
          className="xl:[&_dt]:w-28"
          elements={[
            { libelle: "Matricule", valeur: facture.student.matricule },
            { libelle: "Année scolaire", valeur: facture.year.name },
            {
              libelle: "Émise le",
              valeur: facture.issue_date
                ? `${formatDate(facture.issue_date)}${facture.issued_by ? ` par ${facture.issued_by.label}` : ""}`
                : "Pas encore émise",
            },
          ]}
        />
      </div>
      <Echeances facture={facture} />
      <Lignes facture={facture} />
      <Encaissements facture={facture} />

      <ConfirmDialog
        open={emission}
        onOpenChange={setEmission}
        title="Émettre cette facture ?"
        description={
          <p>
            La facture de {montant(facture.total_minor)} recevra un numéro
            définitif et la famille de {facture.student.display_name} sera
            prévenue. Une facture émise ne se modifie plus : elle peut seulement
            être annulée.
          </p>
        }
        confirmLabel="Émettre la facture"
        loading={emettre.isPending}
        loadingLabel="Émission…"
        error={emettre.error?.message}
        onConfirm={() => emettre.mutate()}
      />
      {annulable ? (
        <DialogueAnnulation
          facture={facture}
          ouvert={annulation}
          surFermeture={() => setAnnulation(false)}
        />
      ) : null}
    </CorpsPage>
  );
}

export function FicheFacture({ id }: { id: string }) {
  const lecture = useLecture<FactureDetaillee>(`/finance/invoices/${id}`);
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur={
        lecture.error?.statut === 404
          ? "Cette facture est introuvable."
          : "La facture n'a pas pu être chargée."
      }
      chargement={
        <CorpsPage largeur="fiche">
          <EntetePage titre="Facture" />
          <SkeletonTable rows={5} columns={3} />
        </CorpsPage>
      }
    >
      {(facture) => <Contenu facture={facture} />}
    </EtatLecture>
  );
}
