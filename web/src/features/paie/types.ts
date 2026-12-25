/** Formes JSON de la paie (contrats § 4.10). */

import type { PageApi } from "@/lib/api/requetes";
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
  /** Versé, sauf des fiches dont le virement n'a pas abouti. */
  | "partially_paid"
  | "paid"
  | "cancelled"
  /** Cycle inverse approuvé : il a annulé l'original. */
  | "applied";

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
  /** Salaires restés dus après un virement refusé ou revenu. */
  unpaid: { currency: Currency; employee_count: number; net_minor: Montant }[];
  total_gross_base_minor: Montant;
  total_net_base_minor: Montant;
  blocking_count: number;
  warning_count: number;
  corrects_run_id: string | null;
  /** Cycle inverse : celui qu'il annule. */
  reverses_run_id: string | null;
  /** Motif du correctif, ou de l'annulation pour un cycle inverse. */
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

/** Cycles, et ceux où des salaires restent dus, quels que soient les filtres. */
export type PageDeCycles = PageApi<Cycle> & {
  unpaid_runs: { id: string; period_label: string; employee_count: number }[];
};

/** Cycle qui annule celui-ci, ou que celui-ci annule. */
export type CyclePendant = {
  id: string;
  period_label: string;
  status: StatutCycle;
  reason: string | null;
  created_by: Auteur;
  created_at: string;
};

/** Ce que les salariés ont à rendre, et ce qui l'est déjà. */
export type Recuperation = {
  currency: Currency;
  employee_count: number;
  amount_minor: Montant;
  /** Retenu sur des paies ou remboursé. */
  recovered_minor: Montant;
  repaid_minor: Montant;
  remaining_minor: Montant;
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
  /** L'annulation demandée ou approuvée de ce cycle. */
  reversal: CyclePendant | null;
  /** Pour un cycle inverse : la paie qu'il annule. */
  reverses: CyclePendant | null;
  recovery: Recuperation[];
  actions: Record<
    | "calculate"
    | "approve"
    | "pay"
    | "pay_payslip"
    | "fail_payslip"
    | "cancel"
    | "correct",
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

export type EtatVersement = "paid" | "pending" | "cancelled";

/** Tentative de versement d'une fiche, de la plus récente à la plus ancienne. */
export type Tentative = {
  id: string;
  status: "paid" | "failed";
  payment_date: string;
  method: string;
  reference: string;
  document_id: string | null;
  recorded_at: string;
  failure_reason: string | null;
  failed_at: string | null;
};

export type FicheDeLigne = {
  id: string;
  number: string;
  payment_status: EtatVersement;
  payments: Tentative[];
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
  payslip: FicheDeLigne | null;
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
  /** Rendu par l'employé lui-même, avec sa référence. */
  repayments: { amount_minor: Montant; reference: string; repaid_on: string }[];
  can_repay: boolean;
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
  payment_status: EtatVersement;
  /** Absente tant que le versement n'a pas abouti. */
  payment_date: string | null;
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
  payment_status: EtatVersement;
  payment: { date: string; method: string; reference: string } | null;
  cancelled_on: string | null;
};
