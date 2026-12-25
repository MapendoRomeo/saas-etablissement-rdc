/** Libellés français des codes de `module-tenant`. */

import { formatLongDate, type Currency } from "@/lib/format";
import type { StatutAnnee } from "@/lib/session/types";
import type { StatutPeriode, TypePeriode } from "@/features/tenant/types";

export const MONNAIES: Record<Currency, string> = {
  USD: "Dollar américain (USD)",
  CDF: "Franc congolais (CDF)",
};

export const STATUTS_ANNEE: Record<StatutAnnee, string> = {
  planned: "En préparation",
  active: "Année en cours",
  closed: "Clôturée",
  archived: "Archivée",
};

export const STATUTS_PERIODE: Record<StatutPeriode, string> = {
  planned: "Planifiée",
  open: "Ouverte",
  closed: "Clôturée",
  locked: "Verrouillée",
};

export const TYPES_PERIODE: Record<TypePeriode, string> = {
  semester: "Semestre",
  trimester: "Trimestre",
  term: "Période",
  custom: "Autre",
};

/** « Du 7 septembre 2026 au 2 juillet 2027 ». */
export function intervalleLong(debut: string, fin: string): string {
  return `Du ${formatLongDate(debut)} au ${formatLongDate(fin)}`;
}

const COURT = new Intl.DateTimeFormat("fr-FR", {
  timeZone: "UTC",
  day: "numeric",
  month: "short",
  year: "numeric",
});

/** « 7 sept. 2026 », pour une date sans heure (`AAAA-MM-JJ`). */
export function dateCourte(date: string): string {
  return COURT.format(new Date(date));
}
