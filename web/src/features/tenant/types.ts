/** Contrats de `module-tenant` (contrats-modules.md § 4.1). */

import type { Currency } from "@/lib/format";
import type { StatutAnnee } from "@/lib/session/types";

export type Ecole = {
  /** `null` tant que l'identité n'a pas été enregistrée. */
  id: string | null;
  name: string;
  legal_name: string | null;
  school_code: string | null;
  approval_number: string | null;
  education_province: string | null;
  district: string | null;
  commune: string | null;
  address: string | null;
  phone: string | null;
  email: string | null;
  motto: string | null;
  base_currency: Currency;
  /** `false` dès qu'une opération financière existe. */
  base_currency_editable: boolean;
  /** Imprimés sur les prochains documents ; un document émis garde les siens. */
  logo: { id: string; width: number; height: number } | null;
  signature: {
    id: string;
    signatory_name: string;
    signatory_title: string;
  } | null;
  version: number;
};

export type CampusEcole = {
  id: string;
  code: string;
  name: string;
  address: string | null;
  phone: string | null;
  is_main: boolean;
  active: boolean;
  class_count: number;
  version: number;
};

/** Donnée de `PERIOD_NOT_READY` : ce qui manque pour noter, et où l'ajouter. */
export type ManquePeriode = { code: string; label: string; href: string };

export type Numerotation = {
  document_type: string;
  label: string;
  prefix: string;
  padding: number;
  per_year: boolean;
  example: string;
  last_number: number;
  /** Prochain rang si la séquence recommence chaque année, ou non. */
  next_yearly: number;
  next_continuous: number;
  issued_count: number;
  version: number;
};

export type StatutPeriode = "planned" | "open" | "closed" | "locked";
export type TypePeriode = "semester" | "trimester" | "term" | "custom";

export type Periode = {
  id: string;
  academic_year_id: string;
  parent_period_id: string | null;
  name: string;
  sequence: number;
  period_type: TypePeriode;
  start_date: string;
  end_date: string;
  status: StatutPeriode;
  grading_open_at: string | null;
  grading_close_at: string | null;
  version: number;
  /** Présents dans le détail d'une année, pour qui gère le calendrier. */
  evaluation_count?: number;
  unpublished_count?: number;
};

export type Annee = {
  id: string;
  name: string;
  start_date: string;
  end_date: string;
  status: StatutAnnee;
  closed_at: string | null;
  version: number;
  periods: Periode[];
  /** Jours sans période entre deux périodes qui se suivent. */
  gaps?: {
    after: string;
    before: string;
    start_date: string;
    end_date: string;
  }[];
};

/** Proposition de `GET /academics/years/template`, à relire avant envoi. */
export type PeriodeProposee = {
  name: string;
  period_type: TypePeriode;
  start_date: string;
  end_date: string;
  periods?: PeriodeProposee[];
};

export type ModeleAnnee = {
  name: string;
  start_date: string;
  end_date: string;
  periods: PeriodeProposee[];
};

export type EtapeConfiguration = {
  code: string;
  label: string;
  done: boolean;
  count: number;
  href: string;
  detail: string | null;
  requires: string[];
};

export type MiseEnService = {
  steps: EtapeConfiguration[];
  completed: boolean;
  year: { id: string; name: string; status: StatutAnnee } | null;
};
