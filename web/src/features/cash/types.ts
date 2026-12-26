/** Formes JSON du module caisse (contrats-modules.md § 4.9). */

import type { PageApi } from "@/lib/api/requetes";
import type { Currency } from "@/lib/format";

export type Auteur = { user_id: string; label: string | null } | null;
export type EleveRef = { id: string; matricule: string; display_name: string };
export type ClasseRef = { id: string; display_name: string };
export type Reference = { id: string; name: string };

export type GenreMode =
  | "cash"
  | "transfer"
  | "mobile_money"
  | "card"
  | "cheque"
  | "other";

export type TypePayeur = "guardian" | "student" | "employee" | "other";

/** Personne du dossier de l'élève, proposée au guichet. */
export type PayeurConnu = {
  type: "guardian" | "student";
  person_id: string;
  name: string;
};

export type ModePaiement = {
  id: string;
  code: string;
  name: string;
  kind: GenreMode;
  requires_reference: boolean;
  active: boolean;
  used: boolean;
  version: number;
};

export type Caissier = { user_id: string; label: string };

export type Caisse = {
  id: string;
  code: string;
  name: string;
  currency: Currency;
  campus: Reference | null;
  active: boolean;
  used: boolean;
  /** Seules personnes qui l'ouvrent ; vide : toutes celles qui encaissent. */
  cashiers: Caissier[];
  /** Je peux l'ouvrir : j'encaisse, et elle n'est pas réservée à d'autres. */
  can_open: boolean;
  open_session: { id: string; opened_at: string; cashier: Auteur } | null;
  last_closing_balance_minor: number | null;
  version: number;
};

export type SessionCaisse = {
  id: string;
  status: "open" | "closed";
  currency: Currency;
  register: Reference & { code: string };
  cashier: Auteur;
  opened_at: string;
  closed_at: string | null;
  closed_by: Auteur;
  opening_balance_minor: number;
  cash_payments_minor: number;
  cash_refunds_minor: number;
  cash_expenses_minor: number;
  cash_expense_returns_minor: number;
  expected_balance_minor: number;
  closing_balance_minor: number | null;
  difference_minor: number | null;
  notes: string | null;
  by_method: {
    method: Reference & { kind: GenreMode };
    count: number;
    amount_minor: number;
  }[];
  reversed_count: number;
};

/** Taux appliqué : 1 `from_currency` vaut `rate` `to_currency`. */
export type TauxApplique = {
  id: string;
  from_currency: Currency;
  to_currency: Currency;
  rate: string;
  effective_at: string;
};

export type FactureDue = {
  id: string;
  number: string;
  label: string | null;
  currency: Currency;
  status: "issued" | "partially_paid";
  issue_date: string;
  due_date: string;
  next_due_date: string;
  total_minor: number;
  paid_minor: number;
  /** Avoirs : ce que la facture ne demande plus. */
  credited_minor?: number;
  balance_minor: number;
  overdue_minor: number;
};

export type CreditDisponible = {
  id: string;
  payment: { id: string; number: string };
  currency: Currency;
  remaining_minor: number;
};

export type SituationEleve = {
  student: EleveRef;
  class: ClasseRef | null;
  /** Tuteurs, le principal en premier. */
  payers: string[];
  /** Tuteurs puis élève ; absents d'une réponse ancienne. */
  known_payers?: PayeurConnu[];
  invoices: FactureDue[];
  credits: CreditDisponible[];
};

export type Guichet = {
  base_currency: Currency;
  today: string;
  exchange_rate: TauxApplique | null;
  methods: (Reference & { kind: GenreMode; requires_reference: boolean })[];
  registers: (Reference & {
    currency: Currency;
    session: { id: string; opened_at: string; mine: boolean } | null;
  })[];
  situation: SituationEleve | null;
};

export type StatutPaiement = "validated" | "reversed";

export type Paiement = {
  id: string;
  number: string;
  status: StatutPaiement;
  /** Réception de l'argent ; `recorded_at` en diffère quand elle précède la saisie. */
  paid_at: string;
  recorded_at?: string;
  student: EleveRef;
  class: ClasseRef | null;
  payer_name: string;
  payer_type?: TypePayeur | null;
  amount_minor: number;
  currency: Currency;
  base_amount_minor: number;
  base_currency: Currency;
  method: Reference & { kind: GenreMode };
  reference: string | null;
  cashier: Auteur;
  receipt: { id: string; number: string } | null;
  refunded_minor: number;
};

export type StatutRemboursement = "requested" | "approved" | "paid" | "rejected";

export type PaiementDetaille = Paiement & {
  year?: Reference & { status: string };
  cash_register: Reference | null;
  cash_session: { id: string; status: "open" | "closed" } | null;
  exchange_rate: TauxApplique | null;
  reversed_at: string | null;
  reversal_reason: string | null;
  reversed_by: Auteur;
  allocations: {
    id: string;
    invoice: { id: string; number: string };
    invoice_currency: Currency;
    amount_invoice_minor: number;
    amount_payment_minor: number;
    amount_base_minor: number;
    created_at: string;
  }[];
  credit: {
    id: string;
    amount_minor: number;
    remaining_minor: number;
    currency: Currency;
    status: "available" | "used" | "refunded" | "cancelled";
  } | null;
  refunds: {
    id: string;
    number: string;
    amount_minor: number;
    currency: Currency;
    status: StatutRemboursement;
    reason: string;
    created_at: string;
    paid_at: string | null;
  }[];
  refundable_minor: number;
  reversible: boolean;
};

export type PagePaiements = PageApi<Paiement> & {
  totals: {
    currency: Currency;
    method: Reference & { kind: GenreMode };
    status: StatutPaiement;
    count: number;
    amount_minor: number;
  }[];
};

/** Argent versé d'avance, pas encore affecté à une facture. */
export type Avance = {
  id: string;
  student: EleveRef;
  class: ClasseRef | null;
  payment: { id: string; number: string };
  currency: Currency;
  amount_minor: number;
  remaining_minor: number;
  created_at: string;
};

export type PageAvances = PageApi<Avance> & {
  totals: {
    currency: Currency;
    count: number;
    student_count: number;
    remaining_minor: number;
  }[];
};

export type Remboursement = {
  id: string;
  number: string;
  status: StatutRemboursement;
  amount_minor: number;
  currency: Currency;
  base_amount_minor: number;
  base_currency: Currency;
  reason: string;
  created_at: string;
  payment: { id: string; number: string; amount_minor: number; currency: Currency };
  student: EleveRef;
  requested_by: Auteur;
  decided_by: Auteur;
  decided_at: string | null;
  decision_note: string | null;
  paid_by: Auteur;
  paid_at: string | null;
  payer_name?: string;
  /** Personne qui a reçu l'argent, une fois versé. */
  beneficiary_name?: string | null;
  method: (Reference & { kind: GenreMode }) | null;
  reference: string | null;
  cash_register: Reference | null;
};

export type Recu = {
  id: string;
  number: string;
  payment_id: string;
  issued_at: string;
  status: StatutPaiement;
  reversed_at: string | null;
  refunded_minor: number;
  checksum: string;
  snapshot: {
    student: EleveRef;
    class_name: string | null;
    amount_minor: number;
    currency: Currency;
    payer_name: string;
  };
};

export type CategorieDepense = {
  id: string;
  code: string;
  name: string;
  active: boolean;
  used: boolean;
  version: number;
};

export type StatutDepense =
  | "draft"
  | "submitted"
  | "approved"
  | "paid"
  | "rejected"
  | "reversed";

export type Depense = {
  id: string;
  number: string;
  status: StatutDepense;
  version: number;
  category: Reference;
  vendor: string | null;
  description: string;
  amount_minor: number;
  currency: Currency;
  base_amount_minor: number;
  base_currency: Currency;
  exchange_rate: TauxApplique | null;
  expense_date: string;
  /** Absente d'une réponse ancienne. */
  year?: Reference & { status: string };
  created_at: string;
  created_by: Auteur;
  /** Deux au-delà du montant choisi par l'école ; absent : une seule. */
  approvals_required?: number;
  first_approved_by?: Auteur;
  first_approved_at?: string | null;
  decided_by: Auteur;
  decided_at: string | null;
  decision_note: string | null;
  paid_by: Auteur;
  paid_at: string | null;
  method: (Reference & { kind: GenreMode }) | null;
  reference: string | null;
  cash_register: Reference | null;
  reversed_by: Auteur;
  reversed_at: string | null;
  reversal_reason: string | null;
  documents: { id: string; title: string; status: string }[];
};

export type PageDepenses = PageApi<Depense> & {
  totals: {
    currency: Currency;
    status: StatutDepense;
    count: number;
    amount_minor: number;
  }[];
};
