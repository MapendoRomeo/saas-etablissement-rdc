"use client";

/** Synthèse des finances : ce qui reste dû, par devise, puis ce qu'il faut décider. */

import * as React from "react";
import Link from "next/link";
import {
  ArrowLeftRight,
  ArrowUpRight,
  Banknote,
  Clock3,
  FilePen,
  FilePlus2,
  Tag,
} from "lucide-react";
import { Avancement } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Tuile } from "@/components/patterns/tuile";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import {
  formatDate,
  formatDateHeure,
  formatMontant,
  formatPercent,
} from "@/lib/format";
import { pageExiste } from "@/lib/navigation/plan";
import { useAnnee, usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import { formatTaux, pluriel } from "@/features/finance/affichage";
import {
  CAPSULE,
  MontantGeant,
  NOM_DEVISE,
  aplatDevise,
} from "@/features/finance/montants";
import type {
  OperationRecente,
  SyntheseFinances,
} from "@/features/finance/types";

function ATraiter({ synthese }: { synthese: SyntheseFinances }) {
  const { peut } = usePermissions();
  const attente = synthese.pending;
  if (!attente) return null;
  const taches = [
    !synthese.current_rate &&
      attente.draft_rates === 0 &&
      peut("exchange_rate.manage") && {
        icone: ArrowLeftRight,
        titre: "Saisir le taux de change",
        detail: "Aucun taux n'est en vigueur entre le dollar et le franc.",
        href: "/finances/taux",
      },
    attente.draft_rates > 0 &&
      peut("exchange_rate.manage") && {
        icone: ArrowLeftRight,
        titre: `Valider ${pluriel(attente.draft_rates, "taux", "taux")} de change`,
        detail: "Un taux saisi ne s'applique qu'après validation.",
        href: "/finances/taux",
      },
    attente.pending_discounts > 0 &&
      peut("fee.manage") && {
        icone: Tag,
        titre: `Décider ${pluriel(attente.pending_discounts, "remise")}`,
        detail: "Le demandeur ne peut pas décider lui-même.",
        href: "/finances/remises?status=pending",
      },
    attente.draft_invoices > 0 &&
      peut("invoice.update") && {
        icone: FilePen,
        titre: `Émettre ${pluriel(attente.draft_invoices, "facture")} en brouillon`,
        detail: "Une facture n'est due qu'une fois émise.",
        href: "/finances/factures?status=draft",
      },
    synthese.overdue_students > 0 && {
      icone: Clock3,
      titre: "Voir les retards de paiement",
      detail: `${pluriel(synthese.overdue_students, "élève")} avec une échéance dépassée.`,
      href: "/finances/factures?vue=soldes&overdue=true",
    },
  ].filter((tache) => tache !== false);
  if (taches.length === 0) return null;
  return (
    <ListeGroupee titre="À traiter">
      {taches.map((tache) => (
        <LigneListe key={tache.href + tache.titre} {...tache} />
      ))}
    </ListeGroupee>
  );
}

/** Une devise, un aplat : deux devises ne s'additionnent jamais. */
function ResteAEncaisser({
  total,
}: {
  total: SyntheseFinances["currency_totals"][number];
}) {
  const id = React.useId();
  const montant = (mineur: number) => formatMontant(mineur, total.currency);
  const credite = total.credited_minor ?? 0;
  // Un avoir n'est plus à encaisser : il sort de la base, pas du facturé.
  const du = total.invoiced_minor - credite;
  // Arrondi comme sur l'accueil ; jamais 100 % tant qu'il reste un solde.
  const part =
    du > 0
      ? Math.min(
          (total.paid_minor / du) * 100,
          total.paid_minor < du ? 99.9 : 100,
        )
      : 0;
  return (
    <section
      aria-labelledby={id}
      className={cn(
        "flex min-w-0 flex-col gap-7 rounded-xl p-6",
        aplatDevise(total.currency),
      )}
    >
      <h2 id={id} className="text-small font-semibold">
        Reste à encaisser en {NOM_DEVISE[total.currency]}
      </h2>
      <MontantGeant mineur={total.balance_minor} devise={total.currency} />
      <div className="mt-auto flex flex-col gap-2">
        {du > 0 ? (
          <Avancement
            fait={total.paid_minor}
            total={du}
            libelle={`${montant(total.paid_minor)} encaissés sur ${montant(total.invoiced_minor)} facturés${credite > 0 ? `, moins ${montant(credite)} d'avoirs` : ""}`}
            className="h-4"
          />
        ) : null}
        <p className="flex flex-wrap justify-between gap-x-4 text-caption tabular">
          <span>
            {montant(total.paid_minor)} encaissés
            {du > 0 ? `, soit ${formatPercent(part)}` : ""}
          </span>
          <span>
            {montant(total.invoiced_minor)} facturés
            {credite > 0 ? `, moins ${montant(credite)} d'avoirs` : ""}
          </span>
        </p>
      </div>
      <div className="flex flex-wrap gap-2">
        <Link href="/finances/factures" className={cn(CAPSULE, "hover:-translate-y-0.5")}>
          {pluriel(total.open_invoices, "facture ouverte", "factures ouvertes")}
          <ArrowUpRight aria-hidden="true" className="size-4" />
        </Link>
        {total.overdue_minor > 0 ? (
          <Link
            href="/finances/factures?overdue=true"
            className={cn(CAPSULE, "hover:-translate-y-0.5")}
          >
            <Clock3 aria-hidden="true" className="size-4 text-alerte" />
            {montant(total.overdue_minor)} en retard
          </Link>
        ) : null}
      </div>
    </section>
  );
}

const ANNULATIONS = new Set<OperationRecente["kind"]>([
  "invoice_voided",
  "payment_reversed",
]);

function nommerOperation(operation: OperationRecente): string {
  const nombre = operation.count;
  switch (operation.kind) {
    case "invoice_issued":
      return nombre > 1
        ? pluriel(nombre, "facture émise", "factures émises")
        : `Facture ${operation.number} émise`;
    case "invoice_voided":
      return `Facture ${operation.number} annulée`;
    case "payment_recorded":
      return `Paiement ${operation.number}`;
    case "payment_reversed":
      return `Paiement ${operation.number} annulé`;
  }
}

function lienOperation(operation: OperationRecente): string | null {
  if (operation.kind.startsWith("payment")) {
    return pageExiste("/finances/paiements")
      ? `/finances/paiements/${operation.id}`
      : null;
  }
  return operation.count > 1
    ? "/finances/factures"
    : `/finances/factures/${operation.id}`;
}

function DernieresOperations({
  operations,
}: {
  operations: readonly OperationRecente[];
}) {
  return (
    <SectionPage titre="Dernières opérations">
      <Tableau
        legende="Dernières opérations"
        lignes={operations}
        cle={(operation) => `${operation.kind}-${operation.id}`}
        colonnes={[
          {
            cle: "operation",
            titre: "Opération",
            rendu: (operation) => {
              const lien = lienOperation(operation);
              const nom = nommerOperation(operation);
              return lien ? (
                <Link href={lien} className="font-medium hover:underline">
                  {nom}
                </Link>
              ) : (
                <span className="font-medium">{nom}</span>
              );
            },
          },
          {
            cle: "concerned",
            titre: "Concerne",
            rendu: (operation) =>
              operation.student_name ?? operation.class_name ?? "Plusieurs classes",
          },
          {
            cle: "actor",
            titre: "Par",
            secondaire: true,
            mobile: "masquee",
            rendu: (operation) => operation.actor?.label ?? "—",
          },
          {
            cle: "date",
            titre: "Date",
            rendu: (operation) => formatDateHeure(operation.occurred_at),
          },
          {
            cle: "amount",
            titre: "Montant",
            alignement: "droite",
            mobile: "valeur",
            rendu: (operation) => {
              const montant = formatMontant(
                operation.amount_minor,
                operation.currency,
              );
              // Une annulation reste dans le journal, mais ne compte plus.
              return ANNULATIONS.has(operation.kind) ? (
                <Statut className="line-through">{montant}</Statut>
              ) : (
                montant
              );
            },
          },
        ]}
      />
    </SectionPage>
  );
}

export function EcranSynthese() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const lecture = useLecture<SyntheseFinances>(
    annee && peut("invoice.read") ? "/finance/balances/overview" : null,
    { parametres: { year_id: annee?.id } },
  );
  const ouverte = annee !== null && !lectureSeule;
  const encaisser =
    ouverte &&
    peut("payment.create") &&
    pageExiste("/finances/paiements/nouveau");
  const facturer = ouverte && peut("invoice.create");

  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Finances"
        precision={annee?.name}
        contexte={
          lecture.data ? `Situation au ${formatDate(lecture.data.date)}` : null
        }
        actions={
          <>
            {encaisser ? (
              <Button asChild>
                <Link href="/finances/paiements/nouveau">
                  <Banknote aria-hidden="true" className="size-4.5" />
                  Encaisser
                </Link>
              </Button>
            ) : null}
            {facturer ? (
              <Button asChild variant={encaisser ? "secondary" : "primary"}>
                <Link href="/finances/factures/facturer">
                  <FilePlus2 aria-hidden="true" className="size-4.5" />
                  Facturer des frais
                </Link>
              </Button>
            ) : null}
          </>
        }
      />
      {!annee ? (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Activez une année pour définir les frais et facturer."
        />
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="La synthèse n'a pas pu être chargée."
          chargement={<div className="min-h-60" aria-busy="true" />}
        >
          {(synthese) => {
            const vierge = synthese.currency_totals.length === 0;
            const taux = synthese.current_rate;
            return (
              <div className="flex flex-col gap-9">
                {vierge ? null : (
                  <div
                    className={cn(
                      "grid gap-3",
                      synthese.currency_totals.length > 1
                        ? "md:grid-cols-2 xl:grid-cols-[minmax(0,5fr)_minmax(0,4fr)_minmax(0,3fr)]"
                        : "md:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]",
                    )}
                  >
                    {synthese.currency_totals.map((total) => (
                      <ResteAEncaisser key={total.currency} total={total} />
                    ))}
                    <Tuile
                      aplat="lilas"
                      titre="Francs pour 1 dollar"
                      valeur={taux ? formatTaux(taux.rate) : "—"}
                      detail={
                        taux
                          ? `en vigueur depuis le ${formatDate(taux.effective_at)}`
                          : "aucun taux en vigueur"
                      }
                      href={
                        peut("exchange_rate.manage") ? "/finances/taux" : undefined
                      }
                      className={cn(
                        "p-6",
                        synthese.currency_totals.length > 1 &&
                          "md:max-xl:col-span-2",
                      )}
                    />
                  </div>
                )}
                <ATraiter synthese={synthese} />
                {synthese.recent.length > 0 ? (
                  <DernieresOperations operations={synthese.recent} />
                ) : (
                  <EmptyState
                    title="Aucune facture n'est encore émise cette année."
                    description="Définissez les frais, puis facturez une classe entière en une fois."
                    action={
                      peut("fee.read") ? (
                        <Button asChild variant="secondary">
                          <Link href="/configuration/finances">
                            Voir la grille des frais
                          </Link>
                        </Button>
                      ) : null
                    }
                  />
                )}
              </div>
            );
          }}
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
