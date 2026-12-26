"use client";

/** Fiche d'un paiement : affectations, reçu, remboursements, annulation. */

import * as React from "react";
import Link from "next/link";
import { Ban, ReceiptText, Undo2 } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
  type ElementDefinition,
} from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure, formatMontant } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import {
  EtatRemboursement,
  EtiquettePaiement,
  PAYEURS,
  dateReception,
  phraseTaux,
  recuAvant,
} from "@/features/cash/affichage";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { DialogueMotif } from "@/features/cash/motif";
import { DemandeRemboursement } from "@/features/cash/remboursements";
import type { PaiementDetaille } from "@/features/cash/types";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { anneeClose } from "@/features/finance/affichage";
import { Coupon, MontantGeant } from "@/features/finance/montants";

export function FichePaiement({ id }: { id: string }) {
  const lecture = useLecture<PaiementDetaille>(`/finance/payments/${id}`);
  return (
    <CorpsPage largeur="fiche">
      <EtatLecture
        lecture={lecture}
        titreErreur="Le paiement n'a pas pu être chargé."
      >
        {(paiement) => <Contenu paiement={paiement} />}
      </EtatLecture>
    </CorpsPage>
  );
}

function Contenu({ paiement: p }: { paiement: PaiementDetaille }) {
  const { peut, peutUn } = usePermissions();
  const [ouvert, setOuvert] = React.useState<"annuler" | "rembourser" | null>(null);
  const fermer = () => setOuvert(null);
  const annulable = peut("payment.update") && p.reversible;
  const remboursable = peut("payment.refund") && p.refundable_minor > 0;
  const close = p.status === "validated" && anneeClose(p.year);
  // Espèces d'une caisse déjà comptée : la correction est un remboursement.
  const cloture =
    !close && p.status === "validated" && p.cash_session?.status === "closed";

  const elements: ElementDefinition[] = [
    ...(p.currency !== p.base_currency
      ? [
          {
            libelle: "Équivalent",
            valeur: formatMontant(p.base_amount_minor, p.base_currency),
          },
        ]
      : []),
    ...(p.exchange_rate
      ? [
          {
            libelle: "Taux appliqué",
            valeur: `${phraseTaux(p.exchange_rate)}, du ${formatDate(p.exchange_rate.effective_at)}`,
          },
        ]
      : []),
    { libelle: "Mode", valeur: p.method.name },
    ...(p.reference ? [{ libelle: "Référence", valeur: p.reference }] : []),
    ...(p.cash_register
      ? [{ libelle: "Caisse", valeur: p.cash_register.name }]
      : []),
    ...(p.payer_type && p.payer_type !== "other"
      ? [{ libelle: "Payeur", valeur: `${p.payer_name}, ${PAYEURS[p.payer_type]}` }]
      : []),
    ...(p.recorded_at && recuAvant(p)
      ? [
          { libelle: "Argent reçu le", valeur: formatDate(p.paid_at) },
          { libelle: "Enregistré le", valeur: formatDateHeure(p.recorded_at) },
        ]
      : []),
    { libelle: "Encaissé par", valeur: p.cashier?.label },
    ...(p.credit
      ? [
          {
            libelle: "Crédit",
            valeur:
              p.credit.status === "cancelled"
                ? "Annulé avec le paiement"
                : `${formatMontant(p.credit.remaining_minor, p.credit.currency)} disponibles sur ${formatMontant(p.credit.amount_minor, p.credit.currency)}`,
          },
        ]
      : []),
  ];

  return (
    <>
      <EntetePage
        titre={`Paiement ${p.number}`}
        avant={<Initiales nom={p.student.display_name} taille="lg" />}
        contexte={[
          <Link
            key="eleve"
            href={`/eleves/${p.student.id}`}
            className="text-action hover:underline"
          >
            {p.student.display_name}
          </Link>,
          p.class?.display_name,
          dateReception(p),
          <EtiquettePaiement key="statut" statut={p.status} />,
        ]}
        actions={
          <>
            {p.receipt ? (
              <Button asChild>
                <Link href={`/finances/recus/${p.receipt.id}`}>
                  <ReceiptText aria-hidden="true" className="size-4.5" />
                  Ouvrir le reçu
                </Link>
              </Button>
            ) : null}
            <MenuActions
              contour
              libelle={`Actions pour ${p.number}`}
              actions={[
                remboursable && {
                  libelle: "Demander un remboursement",
                  icone: Undo2,
                  surChoix: () => setOuvert("rembourser"),
                },
                annulable && {
                  libelle: "Annuler le paiement",
                  icone: Ban,
                  destructive: true,
                  surChoix: () => setOuvert("annuler"),
                },
              ]}
            />
          </>
        }
      />
      {p.status === "reversed" ? (
        <Alerte
          ton="attention"
          titre={`Paiement annulé${p.reversed_at ? ` le ${formatDateHeure(p.reversed_at)}` : ""}${p.reversed_by?.label ? ` par ${p.reversed_by.label}` : ""}`}
        >
          {p.reversal_reason}
        </Alerte>
      ) : null}
      {close && peutUn(["payment.update", "payment.refund"]) ? (
        <Alerte titre={`L'année ${p.year?.name} est clôturée`}>
          Ce paiement ne s&apos;annule plus
          {p.refundable_minor > 0
            ? `. Seule son avance non utilisée, ${formatMontant(p.refundable_minor, p.currency)}, peut encore être remboursée.`
            : " et ne se rembourse plus."}
        </Alerte>
      ) : null}
      {cloture && peut("payment.update") ? (
        <p className="text-small text-texte-2">
          La caisse de ce paiement est clôturée : une correction passe par un
          remboursement.
        </p>
      ) : null}
      <div className="grid items-start gap-x-10 gap-y-7 xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <Coupon
          devise={p.currency}
          annule={p.status === "reversed"}
          haut={
            <div className="flex flex-col gap-3">
              <span className="text-small font-semibold">
                {p.status === "reversed" ? "Montant annulé" : "Montant encaissé"}
              </span>
              <MontantGeant
                mineur={p.amount_minor}
                devise={p.currency}
                className={p.status === "reversed" ? "line-through" : undefined}
              />
            </div>
          }
          bas={
            <p className="flex flex-wrap items-baseline justify-between gap-x-4 text-small">
              <span className="font-semibold">
                {p.receipt ? `Reçu ${p.receipt.number}` : "Sans reçu"}
              </span>
              <span>Payé par {p.payer_name}</span>
            </p>
          }
        />
        <ListeDefinitions elements={elements} />
      </div>
      <SectionPage titre="Factures réglées">
        {p.allocations.length === 0 ? (
          <p className="text-small text-texte-2">
            Aucune facture : le montant est resté en crédit.
          </p>
        ) : (
          <Tableau
            legende="Factures réglées par ce paiement"
            lignes={p.allocations}
            cle={(a) => a.id}
            href={(a) => `/finances/factures/${a.invoice.id}`}
            colonnes={[
              {
                cle: "invoice",
                titre: "Facture",
                rendu: (a) => a.invoice.number,
              },
              {
                cle: "created_at",
                titre: "Affecté le",
                rendu: (a) => formatDate(a.created_at),
              },
              {
                cle: "payment",
                titre: "Part du paiement",
                alignement: "droite",
                mobile: "precision",
                rendu: (a) => formatMontant(a.amount_payment_minor, p.currency),
              },
              {
                cle: "amount",
                titre: "Montant réglé",
                alignement: "droite",
                mobile: "valeur",
                rendu: (a) =>
                  formatMontant(a.amount_invoice_minor, a.invoice_currency),
              },
            ]}
          />
        )}
      </SectionPage>
      {p.refunds.length > 0 ? (
        <SectionPage titre="Remboursements">
          <Tableau
            legende="Remboursements de ce paiement"
            lignes={p.refunds}
            cle={(r) => r.id}
            colonnes={[
              { cle: "number", titre: "Numéro", rendu: (r) => r.number },
              { cle: "reason", titre: "Motif", rendu: (r) => r.reason },
              {
                cle: "status",
                titre: "Statut",
                rendu: (r) => <EtatRemboursement statut={r.status} />,
              },
              {
                cle: "amount",
                titre: "Montant",
                alignement: "droite",
                mobile: "valeur",
                rendu: (r) => formatMontant(r.amount_minor, r.currency),
              },
            ]}
          />
        </SectionPage>
      ) : null}
      {/* Pièces internes : l'API n'en donne aucune à une famille, pas plus que le
          compte du caissier. */}
      {p.cashier?.user_id ? (
        <DocumentsLies
          type="payment"
          id={p.id}
          libelle={p.number}
          titre="Pièces"
        />
      ) : null}
      {ouvert === "annuler" ? (
        <Annulation paiement={p} surFin={fermer} />
      ) : null}
      <Sheet
        open={ouvert === "rembourser"}
        onOpenChange={(suivant) => {
          if (!suivant) fermer();
        }}
      >
        <SheetContent
          titre="Demander un remboursement"
          description={`${p.number}, ${p.student.display_name}`}
        >
          <DemandeRemboursement paiement={p} surFin={fermer} />
        </SheetContent>
      </Sheet>
    </>
  );
}

function Annulation({
  paiement,
  surFin,
}: {
  paiement: PaiementDetaille;
  surFin: () => void;
}) {
  const { executer, dialogue } = useConfirmationIdentite("payment.reverse");
  const annuler = useEcriture<{ reason: string }, PaiementDetaille>({
    chemin: `/finance/payments/${paiement.id}/reverse`,
    invalide: ["/finance"],
    succes: "Paiement annulé.",
    apresSucces: surFin,
  });
  const especes = paiement.method.kind === "cash";
  return (
    <>
      <DialogueMotif
        ouvert
        surFermeture={surFin}
        titre="Annuler ce paiement"
        description={`Les factures réglées redeviennent dues et le reçu porte la mention « annulé ». ${especes ? `Rendez ${formatMontant(paiement.amount_minor, paiement.currency)} en espèces. ` : ""}Cette action est définitive.`}
        libelle="Motif de l'annulation"
        action="Annuler le paiement"
        actionEnCours="Annulation…"
        retour="Garder le paiement"
        destructif
        surEnvoi={(reason) => executer(() => annuler.mutateAsync({ reason }))}
      />
      {dialogue}
    </>
  );
}
