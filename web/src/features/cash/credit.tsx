"use client";

/** Utilisation, sur des factures dues, d'un trop-perçu ou de ce qu'un avoir a rendu (FR-FIN-008). */

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { Button } from "@/components/ui/button";
import { useEcriture } from "@/lib/api/requetes";
import { formatMontant } from "@/lib/format";
import { phraseTaux } from "@/features/cash/affichage";
import { proposerAffectations } from "@/features/cash/repartition";
import type {
  CreditDisponible,
  FactureDue,
  PaiementDetaille,
  TauxApplique,
} from "@/features/cash/types";

export function UtiliserCredit({
  credit,
  factures,
  taux,
}: {
  credit: CreditDisponible;
  factures: readonly FactureDue[];
  taux: TauxApplique | null;
}) {
  const [ouvert, setOuvert] = React.useState(false);
  const affectations = proposerAffectations(
    factures,
    credit.remaining_minor,
    credit.currency,
    taux,
  );
  const concernees = factures.filter((facture) => affectations.has(facture.id));
  const conversion = concernees.some((f) => f.currency !== credit.currency);
  const affecter = useEcriture<void, PaiementDetaille>({
    chemin: `/finance/payments/${credit.payment.id}/allocations`,
    corps: () => ({
      exchange_rate_id: conversion ? (taux?.id ?? null) : null,
      allocations: concernees.map((facture) => ({
        invoice_id: facture.id,
        amount_invoice_minor: affectations.get(facture.id),
      })),
    }),
    idempotente: true,
    invalide: ["/finance"],
    succes: "Crédit affecté aux factures.",
    apresSucces: () => setOuvert(false),
  });
  return (
    <>
      <Alerte
        titre={`Crédit disponible : ${formatMontant(credit.remaining_minor, credit.currency)}`}
        action={
          concernees.length > 0 ? (
            <Button variant="secondary" onClick={() => setOuvert(true)}>
              Utiliser ce crédit
            </Button>
          ) : null
        }
      >
        Reste du paiement {credit.payment.number}.
      </Alerte>
      <ConfirmDialog
        open={ouvert}
        onOpenChange={setOuvert}
        title="Utiliser le crédit de l'élève ?"
        description={
          <>
            <ul className="flex flex-col gap-1">
              {concernees.map((facture) => (
                <li key={facture.id} className="flex justify-between gap-4">
                  <span>{facture.number}</span>
                  <span className="tabular">
                    {formatMontant(affectations.get(facture.id) ?? 0, facture.currency)}
                  </span>
                </li>
              ))}
            </ul>
            {conversion && taux ? (
              <p>Conversion au taux de {phraseTaux(taux)}.</p>
            ) : null}
          </>
        }
        confirmLabel="Régler avec le crédit"
        loading={affecter.isPending}
        error={affecter.error?.message}
        onConfirm={() => affecter.mutate()}
      />
    </>
  );
}
