"use client";

/** Libellés et petits éléments communs aux écrans de paie. */

import * as React from "react";
import {
  Ban,
  CircleCheck,
  Clock,
  EyeOff,
  FileClock,
  Landmark,
  Lock,
  Minus,
  Plus,
  TriangleAlert,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
import {
  formatDate,
  formatDecimal,
  formatMontant,
  type Currency,
} from "@/lib/format";
import type {
  CycleDetail,
  EtatVersement,
  Montant,
  NatureLigne,
  NatureRubrique,
  StatutAvance,
  StatutCycle,
} from "@/features/paie/types";
import type { PageApi } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";

type Presentation = { libelle: string; ton: StatusTone; icone: LucideIcon };

export const STATUTS_CYCLE: Record<StatutCycle, Presentation> = {
  draft: { libelle: "Brouillon", ton: "neutral", icone: FileClock },
  calculated: { libelle: "À approuver", ton: "warning", icone: Clock },
  approved: { libelle: "À verser", ton: "info", icone: Clock },
  partially_paid: {
    libelle: "Versement incomplet",
    ton: "warning",
    icone: TriangleAlert,
  },
  paid: { libelle: "Versé", ton: "success", icone: CircleCheck },
  closed: { libelle: "Clôturé", ton: "neutral", icone: Lock },
  cancelled: { libelle: "Annulé", ton: "neutral", icone: Ban },
  applied: { libelle: "Annulation approuvée", ton: "neutral", icone: Undo2 },
};

/** « Paie, décembre 2026 », ou « Annule la paie de décembre 2026 ». */
export function titreDuCycle(
  cycle: Pick<CycleDetail, "period_label" | "reverses">,
): string {
  return cycle.reverses
    ? `Annule la paie de ${cycle.reverses.period_label.toLowerCase()}`
    : `Paie, ${cycle.period_label.toLowerCase()}`;
}

/** Ce que lit la personne payée : jamais le motif de la banque. */
export function texteVersement(
  etat: EtatVersement,
  date: string | null | undefined,
): string {
  if (etat === "cancelled") return "Annulée";
  return etat === "paid" && date
    ? `Versée le ${formatDate(date)}`
    : "En attente de versement";
}

/** « 1 salaire », « 3 salaires ». */
export const salaires = (nombre: number) =>
  `${nombre} salaire${nombre > 1 ? "s" : ""}`;

/** « Versé » et « Clôturé » sont les états attendus : sans couleur dans une liste. */
export function StatutDuCycle({ statut }: { statut: StatutCycle }) {
  const { libelle, ton, icone } = STATUTS_CYCLE[statut];
  return statut === "paid" || statut === "closed" ? (
    <Statut>{libelle}</Statut>
  ) : (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

export const STATUTS_AVANCE: Record<StatutAvance, string> = {
  requested: "À approuver",
  approved: "En cours",
  repaid: "Remboursée",
  cancelled: "Annulée",
};

export const NATURES: Record<NatureRubrique, string> = {
  earning: "Gain",
  deduction: "Retenue",
  employer_contribution: "Contribution de l'employeur",
};

const REPERES: Record<NatureRubrique, { aplat: Aplat; icone: LucideIcon }> = {
  earning: { aplat: "menthe", icone: Plus },
  deduction: { aplat: "peche", icone: Minus },
  employer_contribution: { aplat: "ciel", icone: Landmark },
};

/** S'ajoute, se retient ou se paie à part : se voit avant de lire. */
export function PastilleNature({ nature }: { nature: NatureRubrique }) {
  const { aplat, icone: Icone } = REPERES[nature];
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex size-9 shrink-0 items-center justify-center rounded-full",
        APLATS[aplat],
      )}
    >
      <Icone strokeWidth={2} className="size-4.5" />
    </span>
  );
}

/** Montant de l'API ; un tiret signale un montant masqué. */
export function texteMontant(valeur: Montant, devise: Currency): string {
  return valeur === null ? "—" : formatMontant(valeur, devise);
}

export function MontantPaie({
  valeur,
  devise,
  deduction = false,
}: {
  valeur: Montant;
  devise: Currency;
  /** Écrit la valeur en négatif : elle vient en moins du brut. */
  deduction?: boolean;
}) {
  if (valeur === null) {
    return (
      <span className="text-texte-3">
        <span aria-hidden="true">—</span>
        <span className="sr-only">montant masqué</span>
      </span>
    );
  }
  return (
    <span className="tabular">
      {formatMontant(deduction ? -valeur : valeur, devise)}
    </span>
  );
}

export function texteTaux(taux: string): string {
  return `${formatDecimal(taux, 4)} %`;
}

/** « 2 jours », « 1,5 heure », « 6 heures de nuit » : pluriel dès deux. */
export function texteQuantite(quantite: string, unite: string): string {
  const [nom = "", ...suite] = unite.split(" ");
  const accorde = Number(quantite) >= 2 && !/[sxz]$/.test(nom) ? `${nom}s` : nom;
  return [formatDecimal(quantite), accorde, ...suite].join(" ");
}

/** Ce qui se soustrait du brut dans la lecture d'une paie. */
export function estDeduction(nature: NatureLigne): boolean {
  return (
    nature === "absence" || nature === "deduction" || nature === "advance"
  );
}

/** Une liste sans pages s'arrête à cent employés : elle le dit, et où est la suite. */
export function ListeCoupee({
  page: { items, total },
  children,
}: {
  page: PageApi<unknown>;
  children: React.ReactNode;
}) {
  if (total <= items.length) return null;
  return (
    <p className="text-small text-texte-2">
      Seuls {items.length} employés sur {total} sont affichés. {children}
    </p>
  );
}

export function AvisMontantsMasques({ totaux = false }: { totaux?: boolean }) {
  return (
    <Alerte
      ton="info"
      titre={
        totaux
          ? "Les salaires de chacun sont masqués"
          : "Les montants sont masqués"
      }
    >
      <span className="inline-flex items-center gap-1.5">
        <EyeOff aria-hidden="true" className="size-4 shrink-0" />
        {totaux
          ? "Votre rôle montre la masse salariale à approuver, sans la permission « Consulter les salaires »."
          : "Votre rôle ne comporte pas la permission « Consulter les salaires »."}
      </span>
    </Alerte>
  );
}

/** Q28 : l'application ne fournit et ne garantit aucun taux légal. */
export function AvisSansTauxLegal() {
  return (
    <Alerte ton="info" titre="Aucun taux légal n'est fourni">
      Les cotisations et l&apos;impôt congolais ne sont pas intégrés.
      L&apos;application applique uniquement les rubriques saisies ici, telles
      quelles : faites-les valider par votre comptable.
    </Alerte>
  );
}
