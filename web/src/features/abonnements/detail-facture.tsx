import { ListeDefinitions, SectionPage } from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import {
  MODES_REGLEMENT,
  type FactureComplete,
} from "@/features/abonnements/types";
import { formatDate, formatDecimal, formatMontant } from "@/lib/format";

/** Contenu d'une facture, identique pour la plateforme et pour l'école. */
export function DetailFacture({ facture }: { facture: FactureComplete }) {
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  return (
    <>
      <SectionPage titre="Détail">
        <ListeDefinitions
          elements={[
            { libelle: "Objet", valeur: facture.description },
            {
              libelle: "Période",
              valeur: `Du ${formatDate(facture.period_start)} au ${formatDate(facture.period_end)}`,
            },
            { libelle: "Émise le", valeur: formatDate(facture.issue_date) },
            { libelle: "À régler avant le", valeur: formatDate(facture.due_date) },
            { libelle: "Montant", valeur: montant(facture.amount_minor) },
            ...(facture.credited_minor > 0
              ? [{ libelle: "Avoirs", valeur: montant(-facture.credited_minor) }]
              : []),
            { libelle: "Réglé", valeur: montant(facture.paid_minor) },
            facture.balance_minor < 0
              ? {
                  libelle: "Trop-perçu à restituer",
                  valeur: montant(-facture.balance_minor),
                }
              : {
                  libelle: "Reste dû",
                  valeur: (
                    <span className="font-semibold">
                      {montant(facture.balance_minor)}
                    </span>
                  ),
                },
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
