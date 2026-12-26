import type { ReactNode } from "react";
import { Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { ListeDefinitions, SectionPage } from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { BoutonPdf } from "@/features/abonnements/bouton-pdf";
import {
  MODES_REGLEMENT,
  type FactureComplete,
} from "@/features/abonnements/types";
import { formatDate, formatDecimal, formatMontant } from "@/lib/format";

/** Ce qu'il reste à régler, et la part déjà réglée. */
function Solde({ facture }: { facture: FactureComplete }) {
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const { balance_minor: solde, paid_minor: regle } = facture;
  const total = facture.amount_minor - facture.credited_minor;
  const avancement = `${montant(regle)} réglés sur ${montant(total)}`;
  return (
    <section
      aria-label="Solde de la facture"
      className="flex flex-col gap-6 rounded-xl bg-beurre p-5 text-encre-beurre md:p-8"
    >
      <div className="flex flex-col">
        <p className="text-small font-semibold">
          {solde < 0 ? "Trop-perçu à restituer" : "Reste dû"}
        </p>
        <GrandChiffre>{montant(Math.abs(solde))}</GrandChiffre>
      </div>
      {total > 0 ? (
        <div className="flex flex-col gap-2.5">
          <Avancement fait={regle} total={total} libelle={avancement} />
          <p className="flex flex-wrap justify-between gap-x-4 text-small">
            <span>{avancement}</span>
            {solde > 0 ? (
              <span className="font-semibold">
                à régler avant le {formatDate(facture.due_date)}
              </span>
            ) : null}
          </p>
        </div>
      ) : null}
    </section>
  );
}

/** Contenu d'une facture, identique pour la plateforme et pour l'école. */
export function DetailFacture({
  facture,
  racine,
  commandes,
}: {
  facture: FactureComplete;
  /** Où lire les PDF : chacun a sa route, avec ses droits. */
  racine: "/platform" | "/subscriptions";
  commandes?: ReactNode;
}) {
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  return (
    <>
      <Solde facture={facture} />
      {commandes}
      <SectionPage titre="Détail">
        <ListeDefinitions
          elements={[
            { libelle: "Objet", valeur: facture.description },
            {
              libelle: "Période",
              valeur: `Du ${formatDate(facture.period_start)} au ${formatDate(facture.period_end)}`,
            },
            { libelle: "Émise le", valeur: formatDate(facture.issue_date) },
            // Tant qu'il reste à régler, la date est écrite dans le solde.
            ...(facture.balance_minor > 0
              ? []
              : [
                  {
                    libelle: "À régler avant le",
                    valeur: formatDate(facture.due_date),
                  },
                ]),
            { libelle: "Montant", valeur: montant(facture.amount_minor) },
            ...(facture.credited_minor > 0
              ? [{ libelle: "Avoirs", valeur: montant(-facture.credited_minor) }]
              : []),
          ]}
        />
      </SectionPage>
      <SectionPage titre="Règlements">
        {facture.payments.length === 0 ? (
          <p className="text-small text-texte-2">
            Aucun règlement n&apos;est enregistré.
          </p>
        ) : (
          <Tableau
            legende="Règlements de la facture"
            lignes={facture.payments}
            cle={(reglement) => reglement.id}
            actions={(reglement) => (
              <BoutonPdf
                chemin={`${racine}/receipts/${reglement.id}/pdf`}
                nomFichier={`recu-${reglement.receipt_number}.pdf`}
                libelle={`Télécharger le reçu ${reglement.receipt_number}`}
                compact
              />
            )}
            colonnes={[
              {
                cle: "receipt",
                titre: "Reçu",
                rendu: (reglement) => reglement.receipt_number,
              },
              {
                cle: "date",
                titre: "Date",
                rendu: (reglement) => formatDate(reglement.paid_on),
              },
              {
                cle: "method",
                titre: "Mode",
                rendu: (reglement) =>
                  [MODES_REGLEMENT[reglement.method], reglement.reference]
                    .filter(Boolean)
                    .join(", "),
              },
              {
                cle: "amount",
                titre: "Montant reçu",
                alignement: "droite",
                mobile: "valeur",
                rendu: (reglement) =>
                  formatMontant(reglement.amount_minor, reglement.currency),
              },
              {
                cle: "applied",
                titre: "Imputé",
                alignement: "droite",
                mobile: "precision",
                rendu: (reglement) =>
                  reglement.exchange_rate
                    ? `${montant(reglement.invoice_amount_minor)} (1 USD = ${formatDecimal(reglement.exchange_rate)} CDF)`
                    : montant(reglement.invoice_amount_minor),
              },
            ]}
          />
        )}
      </SectionPage>
      {facture.credit_notes.length > 0 ? (
        <SectionPage titre="Avoirs">
          <Tableau
            legende="Avoirs de la facture"
            lignes={facture.credit_notes}
            cle={(avoir) => avoir.id}
            colonnes={[
              { cle: "number", titre: "Numéro", rendu: (avoir) => avoir.number },
              {
                cle: "date",
                titre: "Date",
                rendu: (avoir) => formatDate(avoir.created_at),
              },
              { cle: "reason", titre: "Motif", rendu: (avoir) => avoir.reason },
              {
                cle: "amount",
                titre: "Montant",
                alignement: "droite",
                mobile: "valeur",
                rendu: (avoir) => montant(avoir.amount_minor),
              },
            ]}
          />
        </SectionPage>
      ) : null}
    </>
  );
}
