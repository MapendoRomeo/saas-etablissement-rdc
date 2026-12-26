"use client";

/** Journal des paiements, avances et remboursements (US-13-04, US-13-08). */

import * as React from "react";
import Link from "next/link";
import { Plus } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import { formatMontant } from "@/lib/format";
import { SiPermission } from "@/lib/session";
import {
  EtatPaiement,
  dateReception,
  phraseMontants,
} from "@/features/cash/affichage";
import { ListeAvances } from "@/features/cash/avances";
import { ListeRemboursements } from "@/features/cash/remboursements";
import type {
  ModePaiement,
  PagePaiements,
  Paiement,
} from "@/features/cash/types";
import { ChampsPeriode } from "@/features/finance/periode";

const encaisser = (variante: "primary" | "secondary") => (
  <SiPermission code="payment.create">
    <Button asChild variant={variante}>
      <Link href="/finances/paiements/nouveau">
        <Plus aria-hidden="true" className="size-4.5" />
        Encaisser un paiement
      </Link>
    </Button>
  </SiPermission>
);

export function EcranPaiements() {
  return (
    <CorpsPage>
      <EntetePage titre="Paiements" actions={encaisser("primary")} />
      <Onglets
        libelle="Paiements, avances et remboursements"
        onglets={[
          { cle: "paiements", libelle: "Journal", contenu: <Journal /> },
          { cle: "avances", libelle: "Avances", contenu: <ListeAvances /> },
          {
            cle: "remboursements",
            libelle: "Remboursements",
            contenu: <ListeRemboursements />,
          },
        ]}
      />
    </CorpsPage>
  );
}

function Journal() {
  const liste = useListe<Paiement>("/finance/payments", {
    filtres: ["status", "payment_method_id", "currency", "from", "to"],
  });
  const modes = useLecture<{ items: ModePaiement[] }>("/finance/payment-methods");
  const page = liste.lecture.data as PagePaiements | undefined;
  const encaisse = page?.totals.filter((total) => total.status === "validated");
  return (
    <div className="flex flex-col gap-4">
      <ChampsPeriode prefixe="paiements" modifier={liste.modifier} />
      {encaisse && encaisse.length > 0 ? (
        <p className="text-headline" role="status">
          <span className="text-texte-2">Total encaissé sur cette sélection : </span>
          <span className="font-semibold tabular">{phraseMontants(encaisse)}</span>
        </p>
      ) : null}
      <TableauListe
        liste={liste}
        legende="Journal des paiements"
        entite={{ singulier: "paiement", pluriel: "paiements" }}
        recherche="Élève, reçu, payeur, référence"
        filtres={[
          {
            cle: "payment_method_id",
            libelle: "Mode",
            options: (modes.data?.items ?? []).map((mode) => ({
              valeur: mode.id,
              libelle: mode.name,
            })),
          },
          {
            cle: "currency",
            libelle: "Devise",
            options: [
              { valeur: "USD", libelle: "USD" },
              { valeur: "CDF", libelle: "CDF" },
            ],
          },
          {
            cle: "status",
            libelle: "Statut",
            options: [
              { valeur: "validated", libelle: "Encaissés" },
              { valeur: "reversed", libelle: "Annulés" },
            ],
          },
        ]}
        cle={(paiement) => paiement.id}
        href={(paiement) => `/finances/paiements/${paiement.id}`}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            triable: true,
            rendu: (p) => (
              <span className="inline-flex items-center gap-3">
                <Initiales
                  nom={p.student.display_name}
                  taille="sm"
                  className="max-md:hidden"
                />
                {p.student.display_name}
              </span>
            ),
          },
          {
            cle: "paid_at",
            titre: "Reçu le",
            triable: true,
            rendu: dateReception,
          },
          {
            cle: "receipt",
            titre: "N° de reçu",
            rendu: (p) => p.receipt?.number ?? p.number,
            className: "font-mono",
          },
          {
            cle: "class",
            titre: "Classe",
            rendu: (p) => p.class?.display_name ?? "—",
            secondaire: true,
            mobile: "masquee",
          },
          { cle: "method", titre: "Mode", rendu: (p) => p.method.name },
          {
            cle: "status",
            titre: "Statut",
            rendu: (p) => <EtatPaiement statut={p.status} />,
            mobile: "valeur",
          },
          {
            cle: "amount_minor",
            titre: "Montant",
            triable: true,
            alignement: "droite",
            mobile: "valeur",
            rendu: (p) => formatMontant(p.amount_minor, p.currency),
          },
        ]}
        vide={
          <EmptyState
            title="Aucun paiement n'est encore enregistré."
            description="Le premier encaissement apparaîtra ici avec son reçu."
            action={encaisser("secondary")}
          />
        }
      />
    </div>
  );
}
