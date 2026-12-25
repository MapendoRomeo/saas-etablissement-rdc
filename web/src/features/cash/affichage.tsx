/** Libellés et petits rendus partagés par les écrans de caisse. */

import * as React from "react";
import {
  Ban,
  CircleCheck,
  CircleX,
  Clock3,
  FilePen,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import {
  StatusBadge,
  Statut,
  type StatusTone,
} from "@/components/patterns/status-badge";
import { formatDecimal, formatMontant, type Currency } from "@/lib/format";
import type {
  Caissier,
  GenreMode,
  StatutDepense,
  StatutPaiement,
  StatutRemboursement,
  TauxApplique,
} from "@/features/cash/types";

export const GENRES_MODE: Record<GenreMode, string> = {
  cash: "Espèces",
  transfer: "Virement",
  mobile_money: "Mobile money",
  card: "Carte",
  other: "Autre",
};

export const DEVISES: readonly { valeur: Currency; libelle: string }[] = [
  { valeur: "USD", libelle: "USD" },
  { valeur: "CDF", libelle: "CDF" },
];

type Etat = { libelle: string; ton?: StatusTone; icone?: LucideIcon };

const PAIEMENTS: Record<StatutPaiement, Etat> = {
  validated: { libelle: "Encaissé" },
  reversed: { libelle: "Annulé", ton: "danger", icone: Ban },
};

export const REMBOURSEMENTS: Record<StatutRemboursement, Etat> = {
  requested: { libelle: "À approuver", ton: "warning", icone: Clock3 },
  approved: { libelle: "À verser", ton: "info", icone: CircleCheck },
  paid: { libelle: "Versé" },
  rejected: { libelle: "Refusé", ton: "danger", icone: CircleX },
};

export const DEPENSES: Record<StatutDepense, Etat> = {
  draft: { libelle: "Brouillon", ton: "info", icone: FilePen },
  submitted: { libelle: "À approuver", ton: "warning", icone: Clock3 },
  approved: { libelle: "À payer", ton: "info", icone: CircleCheck },
  paid: { libelle: "Payée" },
  rejected: { libelle: "Refusée", ton: "danger", icone: CircleX },
  reversed: { libelle: "Contre-passée", ton: "neutral", icone: Undo2 },
};

function EtatEnLigne({ libelle, ton, icone }: Etat) {
  return (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

/** Étiquette d'une fiche ; un état normal s'écrit simplement. */
function Etiquette({ libelle, ton, icone }: Etat) {
  return ton && icone ? (
    <StatusBadge tone={ton} icon={icone}>
      {libelle}
    </StatusBadge>
  ) : (
    libelle
  );
}

export const EtatPaiement = ({ statut }: { statut: StatutPaiement }) => (
  <EtatEnLigne {...PAIEMENTS[statut]} />
);
export const EtiquettePaiement = ({ statut }: { statut: StatutPaiement }) => (
  <Etiquette {...PAIEMENTS[statut]} />
);
export const EtatRemboursement = ({
  statut,
}: {
  statut: StatutRemboursement;
}) => <EtatEnLigne {...REMBOURSEMENTS[statut]} />;
export const EtatDepense = ({ statut }: { statut: StatutDepense }) => (
  <EtatEnLigne {...DEPENSES[statut]} />
);

/** « Grâce Kalala, Henri Ngoy et Ruth Kabeya ». */
export function nomsCaissiers(caissiers: readonly Caissier[]): string {
  return new Intl.ListFormat("fr").format(caissiers.map(({ label }) => label));
}

/** « 1 USD = 2 847,55 CDF ». */
export function phraseTaux(
  taux: Pick<TauxApplique, "from_currency" | "to_currency" | "rate">,
): string {
  return `1 ${taux.from_currency} = ${formatDecimal(taux.rate, 8)} ${taux.to_currency}`;
}

/** Additionne par devise ; USD et CDF restent séparés. */
export function totauxParDevise(
  lignes: readonly { currency: Currency; amount_minor: number }[],
): { currency: Currency; amount_minor: number }[] {
  const totaux = new Map<Currency, number>();
  for (const { currency, amount_minor } of lignes) {
    totaux.set(currency, (totaux.get(currency) ?? 0) + amount_minor);
  }
  return [...totaux].map(([currency, amount_minor]) => ({
    currency,
    amount_minor,
  }));
}

/** « 1 250,00 USD et 340 000 CDF ». */
export function phraseMontants(
  lignes: readonly { currency: Currency; amount_minor: number }[],
  vide = "aucun montant",
): string {
  const presents = totauxParDevise(lignes).filter((t) => t.amount_minor !== 0);
  return presents.length === 0
    ? vide
    : presents
        .map((t) => formatMontant(t.amount_minor, t.currency))
        .join(" et ");
}
