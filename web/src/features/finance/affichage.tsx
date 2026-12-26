/** Libellés et petits rendus partagés par les écrans de finances. */

import * as React from "react";
import { Ban, Clock3, FilePen } from "lucide-react";
import { StatusBadge, Statut } from "@/components/patterns/status-badge";
import {
  formatDate,
  formatDecimal,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { cn } from "@/lib/utils";
import type {
  AnneeEcriture,
  CritereFrais,
  Facture,
  NatureRemise,
  Niveau,
  Remise,
  StatutFacture,
  TauxChange,
  TypeFrais,
} from "@/features/finance/types";

export const TYPES_FRAIS: Record<TypeFrais, string> = {
  tuition: "Minerval",
  registration: "Inscription",
  exam: "Examen",
  transport: "Transport",
  uniform: "Uniforme",
  canteen: "Cantine",
  activity: "Activité",
  other: "Autre",
};

export const NIVEAUX: Record<Niveau, string> = {
  maternelle: "Maternelle",
  primaire: "Primaire",
  secondaire: "Secondaire",
};

export const NATURES_REMISE: Record<NatureRemise, string> = {
  reduction: "Réduction",
  exemption: "Exonération",
  scholarship: "Bourse",
};

/** Une année clôturée ne change plus : ses écritures se lisent seulement. */
export const anneeClose = (annee: AnneeEcriture | undefined) =>
  annee?.status === "closed" || annee?.status === "archived";

export const STATUTS_FACTURE: Record<StatutFacture, string> = {
  draft: "Brouillon",
  issued: "À payer",
  partially_paid: "Payée en partie",
  paid: "Payée",
  void: "Annulée",
};

/** « 2850.50000000 » → « 2 850,5 ». */
export const formatTaux = (taux: string) => formatDecimal(taux, 8);

/** « 1 USD = 2 850,5 CDF ». */
export function phraseTaux(
  taux: Pick<TauxChange, "from_currency" | "to_currency" | "rate">,
): string {
  return `1 ${taux.from_currency} = ${formatTaux(taux.rate)} ${taux.to_currency}`;
}

type FactureSituee = Pick<
  Facture,
  "status" | "overdue" | "total_minor" | "credited_minor"
>;

/**
 * Le serveur dit « paid » dès que le solde est nul. Quand les avoirs couvrent
 * tout, personne n'a payé : « Payée » laisserait croire à un encaissement.
 */
export function soldeeParAvoir({
  status,
  total_minor,
  credited_minor = 0,
}: Pick<FactureSituee, "total_minor" | "credited_minor"> & {
  status: string;
}): boolean {
  return (
    status === "paid" && credited_minor > 0 && credited_minor >= total_minor
  );
}

const nommerStatut = (facture: FactureSituee) =>
  soldeeParAvoir(facture)
    ? "Soldée par avoir"
    : STATUTS_FACTURE[facture.status];

/** Le retard n'est pas un statut : il s'ajoute à une facture encore due. */
export function EtatFacture({ facture }: { facture: FactureSituee }) {
  if (facture.overdue) {
    return (
      <Statut ton="warning" icone={Clock3}>
        En retard
      </Statut>
    );
  }
  if (facture.status === "void") {
    return (
      <Statut ton="neutral" icone={Ban}>
        Annulée
      </Statut>
    );
  }
  if (facture.status === "draft") {
    return (
      <Statut ton="info" icone={FilePen}>
        Brouillon
      </Statut>
    );
  }
  return <Statut>{nommerStatut(facture)}</Statut>;
}

/** Étiquette de la fiche : absente quand l'état est normal. */
export function EtiquetteFacture({ facture }: { facture: FactureSituee }) {
  if (facture.overdue) {
    return (
      <StatusBadge tone="warning" icon={Clock3}>
        En retard
      </StatusBadge>
    );
  }
  if (facture.status === "void") {
    return (
      <StatusBadge tone="neutral" icon={Ban}>
        Annulée
      </StatusBadge>
    );
  }
  if (facture.status === "draft") {
    return (
      <StatusBadge tone="info" icon={FilePen}>
        Brouillon
      </StatusBadge>
    );
  }
  return nommerStatut(facture);
}

/** Montants de devises différentes : l'un sous l'autre, jamais additionnés. */
export function MontantsParDevise({
  montants,
  vide = "Aucun",
  className,
}: {
  montants: readonly { currency: Currency; montant: number }[];
  vide?: string;
  className?: string;
}) {
  const presents = montants.filter(({ montant }) => montant !== 0);
  if (presents.length === 0) {
    return <span className={cn("text-texte-2", className)}>{vide}</span>;
  }
  return (
    <span className={cn("inline-flex flex-col tabular", className)}>
      {presents.map(({ currency, montant }) => (
        <span key={currency} className="whitespace-nowrap">
          {formatMontant(montant, currency)}
        </span>
      ))}
    </span>
  );
}

/** « 1re année · Électronique ; Internes », ou tout l'établissement. */
export function decrireApplicabilite(criteres: readonly CritereFrais[]): string {
  if (criteres.length === 0) return "Tous les élèves";
  return criteres
    .map((critere) =>
      [
        critere.class?.display_name,
        critere.level && NIVEAUX[critere.level],
        critere.grade?.name,
        critere.section?.name,
        critere.student_category?.name,
        critere.campus?.name,
      ]
        .filter(Boolean)
        .join(" · "),
    )
    // « 1re, 2e, 3e » plutôt que l'ordre de saisie.
    .sort((a, b) => a.localeCompare(b, "fr", { numeric: true }))
    .join(" ; ");
}

export function valeurRemise(
  remise: Pick<
    Remise,
    "discount_type" | "percentage" | "amount_minor" | "currency"
  >,
): string {
  if (remise.discount_type === "percentage") {
    return `${formatDecimal(remise.percentage ?? "0")} %`;
  }
  return formatMontant(remise.amount_minor ?? 0, remise.currency ?? "USD");
}

export const dateOuTiret = (date: string | null) =>
  date ? formatDate(date) : "—";

/** « 1 facture », « 12 factures ». */
export function pluriel(nombre: number, singulier: string, forme?: string) {
  const texte = new Intl.NumberFormat("fr-FR").format(nombre);
  return `${texte} ${nombre > 1 ? (forme ?? `${singulier}s`) : singulier}`;
}
