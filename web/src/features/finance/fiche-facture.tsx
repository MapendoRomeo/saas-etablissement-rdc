"use client";

/** Fiche d'une facture : lignes, échéances, encaissements, avoirs, émission, annulation. */

import * as React from "react";
import {
  Ban,
  Banknote,
  BellRing,
  Clock3,
  FileDown,
  FileMinus,
  FilePlus2,
  ListFilter,
  Send,
} from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampMontant,
  ChampZoneTexte,
  Formulaire,
  montantRequis,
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
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  enUniteMineure,
  formatDate,
  formatDateHeure,
  formatDecimal,
  formatMontant,
} from "@/lib/format";
import { pageExiste } from "@/lib/navigation/plan";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  EtiquetteFacture,
  NATURES_REMISE,
  anneeClose,
  dateOuTiret,
  formatTaux,
  pluriel,
  soldeeParAvoir,
} from "@/features/finance/affichage";
import { BoutonPdf } from "@/features/finance/bouton-pdf";
import {
  ActionsEcheancier,
  type PanneauEcheancier,
} from "@/features/finance/echeancier";
import { useFactureVue } from "@/features/finance/facture-vue";
import {
  CAPSULE,
  ENCRE_DEVISE,
  MontantGeant,
  aplatDevise,
} from "@/features/finance/montants";
import type {
  Avoir,
  EcheanceFacture,
  FactureDetaillee,
  LigneFacture,
  ResultatRelance,
} from "@/features/finance/types";

/** Une écriture sur une facture change aussi les soldes et la synthèse. */
const A_RELIRE = ["/finance/invoices", "/finance/balances", "/finance/discounts"];

function EtatEcheance({
  echeance,
  exigible,
  avecAvoir,
}: {
  echeance: EcheanceFacture;
  exigible: boolean;
  avecAvoir: boolean;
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
    return <Statut>{avecAvoir ? "Soldée" : "Réglée"}</Statut>;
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
          {NATURES_REMISE[remise.nature ?? "reduction"]}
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
  // Les dates accordées à la famille ont remplacé celles de chaque frais.
  const avecDates = !facture.payment_plan;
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
          ...(avecDates
            ? [
                {
                  cle: "due_date",
                  titre: "Échéance",
                  rendu: (ligne: LigneFacture) => (
                    <>
                      {/* Au téléphone, la colonne n'a pas d'en-tête visible. */}
                      <span aria-hidden="true" className="md:hidden">
                        Au plus tard le{" "}
                      </span>
                      {dateOuTiret(ligne.due_date)}
                    </>
                  ),
                },
              ]
            : []),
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
    </SectionPage>
  );
}

/**
 * Échéancier en frise : une case par échéance, large comme son montant, pleine
 * pour ce qui est réglé. C'est un tableau pour qui l'écoute.
 */
function Echeances({ facture }: { facture: FactureDetaillee }) {
  const { peut } = usePermissions();
  const [panneau, setPanneau] = React.useState<PanneauEcheancier>(null);
  const accorde = facture.payment_plan;
  // Ouvert, le panneau reste : c'est lui qui dit pourquoi l'accord est refusé.
  const modifiable =
    panneau !== null ||
    (peut("fee.manage") &&
      !anneeClose(facture.year) &&
      ["issued", "partially_paid"].includes(facture.status));
  if (facture.installments.length === 0 && !modifiable) return null;
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const exigible = !["draft", "void"].includes(facture.status);
  // Un avoir couvre les échéances des frais comme un paiement, sans que rien soit
  // réglé ; celles d'un échéancier, il les baisse.
  const avecAvoir = !accorde && (facture.credited_minor ?? 0) > 0;
  return (
    <SectionPage
      titre={accorde ? "Échéancier accordé" : "Échéancier"}
      aide={
        accorde
          ? `Le ${formatDate(accorde.granted_at)}${accorde.granted_by ? `, par ${accorde.granted_by.label}` : ""}. Motif : ${accorde.reason}`
          : undefined
      }
      actions={
        modifiable ? (
          <ActionsEcheancier
            facture={facture}
            ouvert={panneau}
            surOuverture={setPanneau}
          />
        ) : undefined
      }
    >
      <div
        role="table"
        aria-label="Échéances de la facture"
        className="flex flex-col gap-5 md:flex-row md:flex-wrap md:gap-x-2"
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
                libelle={`${montant(echeance.paid_minor)} ${avecAvoir ? "couverts" : "réglés"} sur ${montant(echeance.amount_minor)}`}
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
              <EtatEcheance
                echeance={echeance}
                exigible={exigible}
                avecAvoir={avecAvoir}
              />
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
  const credite = facture.credited_minor ?? 0;
  const du = facture.total_minor - credite;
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
            {/* Quand rien n'est dû, une barre vide dirait l'inverse. */}
            {du > 0 ? (
              <Avancement
                fait={facture.paid_minor}
                total={du}
                libelle={`${montant(facture.paid_minor)} réglés sur ${montant(du)}${credite > 0 ? ", avoirs déduits" : ""}`}
                className="h-4"
              />
            ) : null}
            <p className="flex flex-wrap justify-between gap-x-4 text-caption tabular">
              <span>Déjà réglé : {montant(facture.paid_minor)}</span>
              {credite > 0 ? <span>Avoirs : {montant(-credite)}</span> : null}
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

/** Ce qui a corrigé la facture, entre son total et ce qui en reste dû. */
function Avoirs({ facture }: { facture: FactureDetaillee }) {
  const avoirs = facture.credit_notes ?? [];
  if (avoirs.length === 0) return null;
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  return (
    <SectionPage titre="Avoirs">
      <Tableau
        legende="Avoirs de la facture"
        lignes={avoirs}
        cle={(avoir) => avoir.id}
        colonnes={[
          { cle: "number", titre: "Numéro", rendu: (avoir) => avoir.number },
          { cle: "reason", titre: "Motif", rendu: (avoir) => avoir.reason },
          {
            cle: "issued_at",
            titre: "Date",
            rendu: (avoir) => formatDate(avoir.issued_at),
          },
          {
            cle: "issued_by",
            titre: "Par",
            secondaire: true,
            mobile: "precision",
            rendu: (avoir) => avoir.issued_by?.label ?? "—",
          },
          {
            cle: "amount",
            titre: "Montant",
            alignement: "droite",
            mobile: "valeur",
            rendu: (avoir) => (
              <span className="flex flex-col items-end">
                {montant(avoir.amount_minor)}
                {avoir.released_minor > 0 ? (
                  <span className="text-caption text-texte-2">
                    dont {montant(avoir.released_minor)} en crédit
                  </span>
                ) : null}
              </span>
            ),
          },
        ]}
        actions={(avoir) => <PdfAvoir avoir={avoir} />}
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

/** « 120,00 » : dans une phrase à deux montants, la devise ne s'écrit qu'une fois. */
const sansDevise = (montant: string) => montant.replace(/\s\S+$/, "");

/**
 * Ce que l'avoir changera, dit avant de valider. Tant que le montant saisi ne
 * convient pas (`null`), la situation actuelle.
 */
function effetAvoir(facture: FactureDetaillee, avoir: number | null): string {
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const solde = facture.balance_minor;
  if (avoir === null) {
    return solde > 0
      ? `Le solde est de ${montant(solde)}.`
      : "Cette facture est déjà réglée.";
  }
  const phrases: string[] = [];
  if (solde > 0) {
    phrases.push(
      `Le solde passera de ${sansDevise(montant(solde))} à ${montant(Math.max(solde - avoir, 0))}.`,
    );
  }
  if (avoir > solde) {
    // Le crédit naît dans la devise reçue au guichet, pas dans celle de la facture.
    const autreDevise = facture.payments.some(
      (paiement) => !paiement.reversed_at && paiement.currency !== facture.currency,
    );
    phrases.push(
      `${montant(avoir - solde)} déjà payés deviendront un crédit pour l'élève${autreDevise ? ", dans la devise du paiement" : ""}.`,
    );
  }
  return phrases.join(" ");
}

function FormulaireAvoir({
  facture: ouverte,
  surFin,
}: {
  facture: FactureDetaillee;
  surFin: () => void;
}) {
  const { facture, ecrire } = useFactureVue(
    ouverte,
    "Vérifiez l'effet de l'avoir, puis validez de nouveau.",
  );
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const credite = facture.credited_minor ?? 0;
  const plafond = facture.total_minor - credite;
  const schema = z.object({
    amount_minor: montantRequis(facture.currency).refine(
      (mineur) => mineur <= plafond,
      credite > 0
        ? `Au plus ${montant(plafond)} : ${montant(credite)} d'avoirs ont déjà été établis.`
        : `L'avoir ne peut pas dépasser la facture, ${montant(plafond)}.`,
    ),
    reason: z
      .string()
      .trim()
      .min(5, "Expliquez la correction en quelques mots.")
      .max(500, "500 caractères au maximum."),
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: { amount_minor: enSaisie(plafond, facture.currency), reason: "" },
  });
  const saisi = enUniteMineure(
    useWatch({ control: formulaire.control, name: "amount_minor" }),
    facture.currency,
  );
  const etablir = useEcriture<z.output<typeof schema>, FactureDetaillee>({
    chemin: `/finance/invoices/${facture.id}/credit-notes`,
    corps: (saisie) => ({ ...saisie, version: facture.version }),
    idempotente: true,
    // Un avoir plus grand que le solde laisse aussi un crédit au guichet.
    invalide: ["/finance"],
    succes: "Avoir établi.",
    apresSucces: surFin,
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "credit_note.issue",
    "Établir un avoir demande de confirmer votre identité.",
  );
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={(saisie) =>
          ecrire(() => executer(() => etablir.mutateAsync(saisie)))
        }
      >
        <ChampMontant
          nom="amount_minor"
          libelle="Montant de l'avoir"
          devise={facture.currency}
          aide={`Au plus ${montant(plafond)}.`}
          className="w-60"
        />
        <p
          role="status"
          className="rounded-lg bg-structure px-4 py-3 text-small font-semibold tabular"
        >
          {effetAvoir(
            facture,
            saisi !== null && saisi > 0 && saisi <= plafond ? saisi : null,
          )}
        </p>
        <ChampZoneTexte
          nom="reason"
          libelle="Motif"
          aide="La famille le verra avec l'avoir."
          lignes={3}
          maxLength={500}
        />
        <ActionsFormulaire
          libelle="Établir l'avoir"
          libelleEnCours="Émission…"
          surAnnulation={surFin}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

function PdfAvoir({ avoir }: { avoir: Avoir }) {
  return (
    <BoutonPdf
      chemin={`/finance/credit-notes/${avoir.id}/pdf`}
      nom={`avoir-${avoir.number}.pdf`}
      echec="L'avoir n'a pas pu être téléchargé."
      variant="ghost"
      size="icone"
      loadingText=""
      aria-label={`Télécharger l'avoir ${avoir.number}`}
    >
      <FileDown aria-hidden="true" className="size-4.5" />
    </BoutonPdf>
  );
}

/** Ce qu'un avoir total a effacé ne se réclame de nouveau que sur demande. */
function DialogueRefaite({
  facture,
  ouvert,
  surFermeture,
}: {
  facture: FactureDetaillee;
  ouvert: boolean;
  surFermeture: () => void;
}) {
  const router = useRouter();
  const refaire = useEcriture<void, FactureDetaillee>({
    chemin: `/finance/invoices/${facture.id}/rebill`,
    corps: () => ({}),
    idempotente: true,
    invalide: A_RELIRE,
    succes: "Brouillon préparé. Vérifiez-le, puis émettez-le.",
    apresSucces: ({ id }) => router.push(`/finances/factures/${id}`),
  });
  return (
    <ConfirmDialog
      open={ouvert}
      onOpenChange={(suite) => {
        if (suite) return;
        refaire.reset();
        surFermeture();
      }}
      title="Facturer de nouveau ces frais ?"
      description={
        <p>
          Un brouillon reprendra les frais de la facture {facture.number}, au
          tarif d&apos;aujourd&apos;hui et avec les remises accordées. La
          famille de {facture.student.display_name} ne le verra qu&apos;une
          fois émis.
        </p>
      }
      confirmLabel="Préparer la facture"
      loading={refaire.isPending}
      loadingLabel="Préparation…"
      error={refaire.error?.message}
      onConfirm={() => refaire.mutate()}
    />
  );
}

/** Une facture se relance une fois par semaine au plus, comme l'API l'exige. */
const JOURS_ENTRE_RELANCES = 7;

const jourKinshasa = (instant: string) =>
  new Intl.DateTimeFormat("en-CA", { timeZone: "Africa/Kinshasa" }).format(
    new Date(instant),
  );

/** `nombre` jours plus tard, au calendrier. */
function dansDesJours(date: string, nombre: number): string {
  const jour = new Date(`${date}T00:00:00Z`);
  jour.setUTCDate(jour.getUTCDate() + nombre);
  return jour.toISOString().slice(0, 10);
}

/** Rappels partis aux parents : quand, par qui, et quand le suivant sera possible. */
function Relances({ facture }: { facture: FactureDetaillee }) {
  const { peut } = usePermissions();
  const [demande, setDemande] = React.useState(false);
  const relancer = useEcriture<void, ResultatRelance>({
    chemin: "/finance/invoices/reminders",
    corps: () => ({ invoice_ids: [facture.id] }),
    invalide: A_RELIRE,
    succes: ({ accounts }) => `Rappel envoyé à ${pluriel(accounts, "personne")}.`,
    apresSucces: () => setDemande(false),
  });
  const relances = facture.reminders;
  // Absentes, c'est une famille qui lit : ce suivi ne la regarde pas.
  if (!relances || (relances.length === 0 && !facture.overdue)) return null;
  const prochain = relances[0]
    ? dansDesJours(jourKinshasa(relances[0].sent_at), JOURS_ENTRE_RELANCES)
    : null;
  const troptot = prochain !== null && prochain > aujourdhui();
  const relancable = facture.overdue && peut("invoice.update");
  return (
    <SectionPage
      titre="Rappels à la famille"
      aide={
        relancable && troptot
          ? `Une facture se rappelle une fois par semaine au plus : prochain rappel possible le ${formatDate(prochain)}.`
          : undefined
      }
      actions={
        relancable && !troptot ? (
          <Button
            variant="secondary"
            onClick={() => {
              relancer.reset();
              setDemande(true);
            }}
          >
            <BellRing aria-hidden="true" className="size-4.5" />
            Relancer la famille
          </Button>
        ) : undefined
      }
    >
      {relances.length === 0 ? (
        <p className="text-small text-texte-2">
          Aucun rappel n&apos;a encore été envoyé pour cette facture.
        </p>
      ) : (
        <Tableau
          legende="Rappels envoyés"
          lignes={relances}
          cle={(relance) => relance.id}
          colonnes={[
            {
              cle: "sent_at",
              titre: "Envoyé le",
              rendu: (relance) => formatDateHeure(relance.sent_at),
            },
            {
              cle: "sent_by",
              titre: "Par",
              mobile: "precision",
              rendu: (relance) => relance.sent_by?.label ?? "—",
            },
            {
              cle: "recipients",
              titre: "Reçu par",
              alignement: "droite",
              mobile: "valeur",
              rendu: (relance) => pluriel(relance.recipients, "personne"),
            },
          ]}
        />
      )}
      <ConfirmDialog
        open={demande}
        onOpenChange={setDemande}
        title="Relancer la famille ?"
        description={
          <p>
            Les parents de {facture.student.display_name} reçoivent un rappel
            dans l&apos;application, et par e-mail sauf s&apos;ils l&apos;ont refusé.
            Le message ne dit aucun montant.
          </p>
        }
        confirmLabel="Envoyer le rappel"
        loading={relancer.isPending}
        loadingLabel="Envoi…"
        error={relancer.error?.message}
        onConfirm={() => relancer.mutate()}
      />
    </SectionPage>
  );
}

function Contenu({ facture }: { facture: FactureDetaillee }) {
  const { peut, peutUn } = usePermissions();
  const [emission, setEmission] = React.useState(false);
  const [annulation, setAnnulation] = React.useState(false);
  const [avoir, setAvoir] = React.useState(false);
  const [refaite, setRefaite] = React.useState(false);
  const emettre = useEcriture<void, FactureDetaillee>({
    chemin: `/finance/invoices/${facture.id}/issue`,
    corps: () => ({}),
    invalide: A_RELIRE,
    succes: (emise) => `Facture ${emise.number} émise.`,
    apresSucces: () => setEmission(false),
  });
  const brouillon = facture.status === "draft";
  const close = anneeClose(facture.year);
  const encaissable =
    ["issued", "partially_paid"].includes(facture.status) &&
    peut("payment.create") &&
    pageExiste("/finances/paiements/nouveau");
  const credite = facture.credited_minor ?? 0;
  const annulable =
    peut("invoice.void") &&
    !close &&
    facture.status !== "void" &&
    facture.paid_minor === 0 &&
    credite === 0;
  const creditable =
    peut("invoice.void") &&
    !close &&
    !["draft", "void"].includes(facture.status) &&
    facture.total_minor > credite;
  const refaisable =
    peut("invoice.create") && !close && soldeeParAvoir(facture);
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
            {brouillon && !close && peut("invoice.update") ? (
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
            <BoutonPdf
              chemin={`/finance/invoices/${facture.id}/pdf`}
              nom={`facture-${facture.number ?? "brouillon"}.pdf`}
              echec="La facture n'a pas pu être téléchargée."
              variant="secondary"
              loadingText="Préparation…"
            >
              <FileDown aria-hidden="true" className="size-4.5" />
              Télécharger
            </BoutonPdf>
            <MenuActions
              libelle="Autres actions sur la facture"
              contour
              actions={[
                {
                  libelle: "Voir les factures de l'élève",
                  icone: ListFilter,
                  href: `/finances/factures?q=${encodeURIComponent(facture.student.matricule)}`,
                },
                creditable && {
                  libelle: "Établir un avoir",
                  icone: FileMinus,
                  surChoix: () => setAvoir(true),
                },
                refaisable && {
                  libelle: "Facturer de nouveau",
                  icone: FilePlus2,
                  surChoix: () => setRefaite(true),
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

      {close &&
      facture.status !== "void" &&
      peutUn(["invoice.update", "invoice.void", "fee.manage"]) ? (
        <Alerte titre={`L'année ${facture.year.name} est clôturée`}>
          {brouillon
            ? "Ce brouillon ne s'émet plus : aucune facture ne s'ajoute à une année clôturée."
            : facture.balance_minor > 0
              ? "Le reste à payer s'encaisse toujours. La facture, elle, ne change plus : ni annulation, ni avoir, ni nouvelles dates."
              : "Cette facture ne change plus : ni annulation, ni avoir, ni nouvelles dates."}
        </Alerte>
      ) : null}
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
      <Relances facture={facture} />
      <Lignes facture={facture} />
      <Avoirs facture={facture} />
      <Encaissements facture={facture} />

      <ConfirmDialog
        open={emission}
        onOpenChange={setEmission}
        title="Émettre cette facture ?"
        description={
          <p>
            La facture de {montant(facture.total_minor)} recevra un numéro
            définitif et la famille de {facture.student.display_name} sera
            prévenue. Une facture émise ne se modifie plus : une erreur se
            corrige par un avoir.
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
      {refaisable ? (
        <DialogueRefaite
          facture={facture}
          ouvert={refaite}
          surFermeture={() => setRefaite(false)}
        />
      ) : null}
      {/* Ouvert, il reste : c'est lui qui dit pourquoi un avoir est refusé. */}
      {creditable || avoir ? (
        <Dialog open={avoir} onOpenChange={setAvoir}>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>Établir un avoir</DialogTitle>
              <DialogDescription>
                Il corrige la facture {facture.number} de{" "}
                {facture.student.display_name}, qui reste telle qu&apos;elle a
                été émise. Un avoir est définitif.
              </DialogDescription>
            </DialogHeader>
            <FormulaireAvoir facture={facture} surFin={() => setAvoir(false)} />
          </DialogContent>
        </Dialog>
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
