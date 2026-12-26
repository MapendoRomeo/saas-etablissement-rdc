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

/** Grandes parties d'une année, dans les mots de l'école. */
export const DECOUPAGES = {
  semester: {
    choix: "Semestres",
    nom: "Semestre",
    ajouter: "Ajouter un semestre",
    proposer: "Proposer deux semestres de deux périodes",
    aide: "Chaque semestre contient ses périodes, sans chevauchement.",
  },
  trimester: {
    choix: "Trimestres",
    nom: "Trimestre",
    ajouter: "Ajouter un trimestre",
    proposer: "Proposer trois trimestres de deux périodes",
    aide: "Chaque trimestre contient ses périodes, sans chevauchement.",
  },
  custom: {
    choix: "Autre",
    nom: "Nom",
    ajouter: "Ajouter une partie de l'année",
    proposer: null,
    aide: "Nommez vous-même les parties de l'année. Chacune peut contenir des périodes, sans chevauchement.",
  },
} as const;

export type Decoupage = keyof typeof DECOUPAGES;

/** Découpage d'une année d'après ses parties ; une période seule se nomme librement. */
export function decoupageDe(types: readonly TypePeriode[]): Decoupage {
  const [premier = "semester"] = types;
  return premier === "term" ? "custom" : premier;
}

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
