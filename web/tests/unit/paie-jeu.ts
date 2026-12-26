/** Cycle de paie des essais : une enseignante, un mois, en dollars. */

import type {
  ActionCycle,
  Avance,
  CycleDetail,
  LignePaie,
  PageDeCycles,
} from "@/features/paie/types";

export const NON: ActionCycle = { visible: false, allowed: false, reason: null };
export const OUI: ActionCycle = { visible: true, allowed: true, reason: null };

export const KABILA = {
  id: "e-1",
  display_name: "Kabila Aline",
  employee_number: "EMP-00001",
  function_title: "Enseignante",
};
export const NGOY = {
  id: "e-2",
  display_name: "Ngoy Henri",
  employee_number: "EMP-00002",
};

/** Un mois sans absence ni heures. */
export const AUCUNE_VARIABLE = {
  items: [],
  page: 1,
  page_size: 1,
  total: 0,
  summary: { absences: 0, quantities: 0, hours: 0 },
  run: null,
};

export function cycle(partiel: Partial<CycleDetail> = {}): CycleDetail {
  return {
    id: "c-1",
    period_label: "Décembre 2026",
    period_start: "2026-12-01",
    period_end: "2026-12-31",
    payment_date: null,
    working_days: null,
    status: "calculated",
    base_currency: "USD",
    exchange_rate: null,
    employee_count: 1,
    excluded_count: 0,
    totals: [
      {
        currency: "USD",
        employee_count: 1,
        gross_minor: 44_000,
        deductions_minor: 2_200,
        advances_minor: 10_000,
        employer_minor: 0,
        already_settled_minor: 0,
        overpaid_minor: 0,
        net_minor: 31_800,
        base_net_minor: 31_800,
      },
    ],
    total_gross_base_minor: 44_000,
    total_net_base_minor: 31_800,
    blocking_count: 0,
    warning_count: 0,
    unpaid: [],
    corrects_run_id: null,
    reverses_run_id: null,
    correction_reason: null,
    cancel_reason: null,
    approval_exception_reason: null,
    payment_exception_reason: null,
    created_by: { user_id: "u-9", label: "Grâce Kalala" },
    approved_by: null,
    paid_by: null,
    closed_by: null,
    cancelled_by: null,
    created_at: "2026-12-20T08:00:00Z",
    calculated_at: "2026-12-20T08:05:00Z",
    approved_at: null,
    paid_at: null,
    closed_at: null,
    cancelled_at: null,
    amounts_visible: true,
    totals_visible: true,
    version: 4,
    findings: [],
    breakdown: [
      { kind: "base", label: "Salaire de base", currency: "USD", employee_count: 1, amount_minor: 40_000 },
      { kind: "earning", label: "Prime", currency: "USD", employee_count: 1, amount_minor: 4_000 },
      { kind: "deduction", label: "Retenue d'essai", currency: "USD", employee_count: 1, amount_minor: 2_200 },
      { kind: "advance", label: "Avances", currency: "USD", employee_count: 1, amount_minor: 10_000 },
    ],
    exclusions: [],
    exceptional_payments: [],
    corrections: [],
    payment: null,
    payouts: [],
    reversal: null,
    reverses: null,
    recovery: [],
    actions: {
      calculate: NON,
      approve: NON,
      pay: NON,
      pay_payslip: NON,
      fail_payslip: NON,
      close: NON,
      cancel: NON,
      correct: NON,
    },
    ...partiel,
  };
}

export const LIGNE: LignePaie = {
  id: "l-1",
  employee: KABILA,
  contract_id: "k-1",
  currency: "USD",
  days_covered: 22,
  days_in_period: 31,
  base_salary_minor: 40_000,
  gross_minor: 44_000,
  deductions_minor: 2_200,
  advances_minor: 10_000,
  employer_minor: 0,
  already_settled_minor: 0,
  overpaid_minor: 0,
  net_minor: 31_800,
  base_net_minor: 31_800,
  lines: [
    { kind: "base", label: "Salaire de base", percentage: null, base_amount_minor: null, amount_minor: 40_000, note: "22 jours sur 31" },
    { kind: "earning", label: "Prime", percentage: "10", base_amount_minor: 40_000, amount_minor: 4_000, note: null },
    { kind: "deduction", label: "Retenue d'essai", percentage: "5", base_amount_minor: 44_000, amount_minor: 2_200, note: null },
    { kind: "advance", label: "Avance du 02/12/2026", percentage: null, base_amount_minor: null, amount_minor: 10_000, note: "Soins" },
  ],
  payslip: null,
};

export const page = (items: unknown[], restent: PageDeCycles["unpaid_runs"] = []) => ({
  corps: {
    items,
    page: 1,
    page_size: 100,
    total: items.length,
    unpaid_runs: restent,
  },
});

/** Les cent premiers employés d'une école qui en paie deux cent quarante. */
export const centSur240 = (modele: LignePaie | Avance) => ({
  corps: {
    ...page(
      Array.from({ length: 100 }, (_, rang) => ({
        ...modele,
        id: `x-${rang}`,
        employee: { ...KABILA, display_name: `Employé ${rang + 1}` },
      })),
    ).corps,
    total: 240,
  },
});

/** Refus de l'API. */
export const refus = (
  code: string,
  message: string,
  statut = 409,
  details: string[] = [],
) => ({
  statut,
  corps: { code, message, details, request_id: "req_1" },
});

/** Kabila n'a pas reçu son virement. */
export const FICHE_DUE: LignePaie = {
  ...LIGNE,
  payslip: {
    id: "f-1",
    number: "FDP-2026-00001",
    payment_status: "pending",
    payments: [
      {
        id: "v-1",
        status: "failed",
        payment_date: "2026-12-28",
        method: "Virement bancaire",
        reference: "VIR-2026-0042",
        document_id: null,
        recorded_at: "2026-12-28T09:00:00Z",
        failure_reason: "Compte clôturé",
        failed_at: "2026-12-28T09:00:00Z",
        currency: "USD",
        amount_minor: 31_800,
        rounding_minor: 0,
        exchange_rate: null,
      },
    ],
  },
};

export const MODES = {
  "GET /finance/payment-methods": {
    corps: { items: [{ id: "m-1", name: "Virement bancaire", active: true }] },
  },
};

export const incomplet = (partiel: Partial<CycleDetail> = {}) =>
  cycle({
    status: "partially_paid",
    employee_count: 2,
    unpaid: [{ currency: "USD", employee_count: 1, net_minor: 31_800 }],
    paid_at: "2026-12-28T09:00:00Z",
    actions: { ...cycle().actions, pay_payslip: OUI, fail_payslip: OUI },
    ...partiel,
  });

/** Le même, une fois versé. */
export const versee = (document_id: string | null = null): LignePaie => ({
  ...FICHE_DUE,
  payslip: {
    ...FICHE_DUE.payslip!,
    payment_status: "paid",
    payments: [
      {
        ...FICHE_DUE.payslip!.payments[0]!,
        status: "paid",
        document_id,
        failure_reason: null,
        failed_at: null,
      },
    ],
  },
});
