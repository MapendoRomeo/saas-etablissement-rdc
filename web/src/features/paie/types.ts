/** Formes JSON de la paie (contrats § 4.10). */

import type { Currency } from "@/lib/format";

/** `null` : montant masqué, faute de la permission `salary.read`. */
export type Montant = number | null;

export type Auteur = { user_id: string; label: string };

export type EmployeRef = {
  id: string;
  display_name: string;
  employee_number: string;
  function_title?: string;
};

export type StatutCycle =
  | "draft"
  | "calculated"
  | "approved"
  | "paid"
  | "cancelled";

export type TotalDevise = {
  currency: Currency;
  employee_count: number;
  gross_minor: Montant;
  deductions_minor: Montant;
  advances_minor: Montant;
  employer_minor: Montant;
  already_settled_minor: Montant;
  overpaid_minor: Montant;
  net_minor: Montant;
  base_net_minor: Montant;
};

export type Cycle = {
  id: string;
  period_label: string;
  period_start: string;
  period_end: string;
  payment_date: string | null;
  /** Saisis par l'école, pour retenir les absences non payées. */
  working_days: string | null;
  status: StatutCycle;
  base_currency: Currency;
  exchange_rate: {
    id: string;
    from_currency: Currency;
    to_currency: Currency;
    rate: string;
    effective_at: string;
  } | null;
  employee_count: number;
  excluded_count: number;
  totals: TotalDevise[];
  total_gross_base_minor: Montant;
  total_net_base_minor: Montant;
  blocking_count: number;
  warning_count: number;
  corrects_run_id: string | null;
  correction_reason: string | null;
  cancel_reason: string | null;
  approval_exception_reason: string | null;
  created_by: Auteur;
  approved_by: Auteur | null;
  paid_by: Auteur | null;
  cancelled_by: Auteur | null;
  created_at: string;
  calculated_at: string | null;
  approved_at: string | null;
  paid_at: string | null;
  cancelled_at: string | null;
  /** Montants de chaque salarié (`salary.read`). */
  amounts_visible: boolean;
  /** Masse salariale : aussi pour qui approuve le cycle. */
  totals_visible: boolean;
  version: number;
};

export type Constat = {
  code: string;
  severity: "blocking" | "warning";
  employee: EmployeRef | null;
  message: string;
  amounts: {
    currency: Currency;
    gross_minor?: Montant;
    deductions_minor?: Montant;
    missing_minor?: Montant;
    overpaid_minor?: Montant;
  } | null;
};

export type NatureLigne =
  | "base"
  | "absence"
  | "earning"
  | "deduction"
  | "advance"
  | "employer_contribution";

export type PosteRepartition = {
  kind: NatureLigne;
  label: string;
  currency: Currency;
  employee_count: number;
  amount_minor: Montant;
};

export type ActionCycle = {
  visible: boolean;
  allowed: boolean;
  reason: string | null;
};

export type Exclusion = {
  employee: EmployeRef;
  reason: string;
  excluded_by: Auteur;
};

export type CycleDetail = Cycle & {
  findings: Constat[];
  breakdown: PosteRepartition[];
  exclusions: Exclusion[];
  corrections: {
    id: string;
    period_label: string;
    status: StatutCycle;
    created_at: string;
  }[];
  payment: {
    payment_date: string;
    method: string;
    reference: string;
    base_amount_minor: Montant;
    document_id: string | null;
    recorded_at: string;
  } | null;
  actions: Record<
    "calculate" | "approve" | "pay" | "cancel" | "correct",
    ActionCycle
  >;
};

export type LigneRubrique = {
  kind: NatureLigne;
  label: string;
  percentage: string | null;
  /** Jours d'absence ou unités payées ; absente des fiches plus anciennes. */
  quantity?: string | null;
  /** Assiette d'un pourcentage, prix d'une unité. */
  base_amount_minor: Montant;
  amount_minor: Montant;
  note: string | null;
};

export type LignePaie = {
  id: string;
  employee: EmployeRef;
  contract_id: string;
  currency: Currency;
  days_covered: number | null;
  days_in_period: number | null;
  base_salary_minor: Montant;
  gross_minor: Montant;
  deductions_minor: Montant;
  advances_minor: Montant;
  employer_minor: Montant;
  already_settled_minor: Montant;
  overpaid_minor: Montant;
  net_minor: Montant;
  base_net_minor: Montant;
  lines: LigneRubrique[];
  payslip: { id: string; number: string } | null;
};

export type NatureRubrique = "earning" | "deduction" | "employer_contribution";

export type ModeCalcul = "percentage" | "fixed" | "per_unit";

export type Rubrique = {
  id: string;
  code: string;
  name: string;
  kind: NatureRubrique;
  calculation_type: ModeCalcul;
  base: "base_salary" | "gross";
  default_percentage: string | null;
  default_amount_minor: Montant;
  currency: Currency | null;
  /** « heure », « jour » : seulement pour une rubrique à l'unité. */
  unit_label: string | null;
  mandatory: boolean;
  sequence: number;
  active: boolean;
  contract_count: number;
  used: boolean;
  version: number;
};

export type EmployePaye = {
  id: string;
  display_name: string;
  employee_number: string;
  function_title: string;
  status: string;
  contract: {
    id: string;
    status: string;
    start_date: string;
    end_date: string | null;
    currency: Currency;
    salary_minor: Montant;
  } | null;
  components_count: number;
  advances_remaining_minor: Montant;
};

export type RubriqueContrat = {
  id: string;
  component: Pick<
    Rubrique,
    "id" | "code" | "name" | "kind" | "calculation_type" | "base"
  >;
  percentage: string | null;
  amount_minor: Montant;
  currency: Currency;
  reason: string | null;
  effective_from: string;
  effective_to: string | null;
  current: boolean;
  used: boolean;
};

/** Absence non payée, ou unités d'une rubrique comptées pour un mois. */
export type Variable = {
  id: string;
  employee: EmployeRef;
  /** « 2026-12 » */
  month: string;
  kind: "absence" | "quantity";
  component: { id: string; name: string; unit_label: string } | null;
  quantity: string;
  reason: string | null;
  /** Reprise par une paie approuvée ou versée : elle ne change plus. */
  locked: boolean;
  version: number;
};

export type VariablesDuMois = {
  items: Variable[];
  /** Paie du mois, si elle est préparée. */
  run: { id: string; status: StatutCycle } | null;
};

export type StatutAvance = "requested" | "approved" | "repaid" | "cancelled";

export type Avance = {
  id: string;
  employee: EmployeRef;
  amount_minor: Montant;
  remaining_minor: Montant;
  reserved_minor: Montant;
  installment_minor: Montant;
  currency: Currency;
  request_date: string;
  reason: string;
  status: StatutAvance;
  requested_by: Auteur;
  approved_by: Auteur | null;
  approved_at: string | null;
  cancel_reason: string | null;
  origin_run_id: string | null;
  can_approve: boolean;
  can_cancel: boolean;
};

export type MaFiche = {
  id: string;
  number: string;
  period_label: string;
  currency: Currency;
  gross_minor: number;
  net_minor: number;
  payment_date: string;
  correction: boolean;
};

export type Fiche = {
  id: string;
  number: string;
  own: boolean;
  currency: Currency;
  base_currency: Currency;
  run: { id: string; period_label: string };
  employee: EmployeRef;
  lines: LigneRubrique[];
  totals: {
    gross_minor: number;
    deductions_minor: number;
    advances_minor: number;
    already_settled_minor: number;
    overpaid_minor: number;
    net_minor: number;
    base_net_minor: number;
  };
  payment: { date: string; method: string; reference: string };
};
