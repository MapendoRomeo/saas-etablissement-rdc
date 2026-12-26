/** Contrat de l'espace famille (contrats-modules § 4.12), en lecture seule. */

import type { Currency } from "@/lib/format";

export type Reference = { id: string; name: string };
export type ReferenceNommee = { id: string; display_name: string };

export type SoldeDevise = {
  currency: Currency;
  balance_minor: number;
  overdue_minor: number;
};

export type Enfant = {
  student: ReferenceNommee & { matricule: string; first_name: string };
  class: ReferenceNommee | null;
  /** `self` : le compte est celui de l'élève lui-même. */
  relationship_type: string;
  year: Reference | null;
  alerts: {
    absences_30d: number;
    /** Part des absences qui sont des cours manqués, non des journées. */
    absent_lessons_30d: number;
    late_30d: number;
    unread_report_cards: number;
    /** `null` : ce compte n'a pas accès aux finances. */
    overdue_invoices: number | null;
  };
  latest_report_card: {
    id: string;
    type: TypeBulletin;
    period: Reference | null;
    percentage: string;
    rank: number | null;
    class_size: number;
    published_at: string;
  } | null;
  balances: SoldeDevise[] | null;
};

export type Note = {
  id: string;
  title: string;
  category: Reference;
  period_id: string;
  date: string;
  score: string | null;
  max_score: string;
  is_absent: boolean;
  comment: string | null;
};

export type NotesEnfant = {
  periods: {
    id: string;
    name: string;
    status: string;
    parent_period_id: string | null;
  }[];
  subjects: {
    subject: Reference;
    coefficient: string;
    teacher: ReferenceNommee | null;
    evaluations: Note[];
  }[];
};

export type TypeBulletin = "periodic" | "semester" | "annual";

export type Bulletin = {
  id: string;
  number: string;
  period: Reference | null;
  type: TypeBulletin;
  year: Reference;
  class: ReferenceNommee;
  percentage: string;
  rank: number | null;
  class_size: number;
  decision: string | null;
  published_at: string;
  unread: boolean;
};

export type StatutPresence = "absent" | "absent_justified" | "late";

export type Assiduite = {
  from: string | null;
  to: string | null;
  summary: {
    present: number;
    absent: number;
    justified: number;
    late: number;
    total: number;
    rate: string | null;
    /** Part de `absent` et de `justified` relevée cours par cours. */
    absent_lessons: number;
    justified_lessons: number;
  };
  /** Absences et retards seulement, du plus récent au plus ancien. */
  records: {
    date: string;
    session_type: "daily" | "half_day" | "course";
    half_day: "morning" | "afternoon" | null;
    slot_label: string | null;
    start_time: string | null;
    subject_name: string | null;
    status: StatutPresence;
    minutes_late: number | null;
    /** Faux si l'appel de la journée compte à la place de ce cours. */
    counted: boolean;
  }[];
};

export type Cours = {
  id: string;
  /** 1 = lundi … 7 = dimanche. */
  day_of_week: number;
  start_time: string;
  end_time: string;
  subject: Reference;
  teacher: ReferenceNommee;
  room: Reference | null;
};

export type EmploiDuTemps = {
  class: ReferenceNommee | null;
  entries: Cours[];
  status: "published" | null;
  published_at: string | null;
};

export type Facture = {
  id: string;
  number: string;
  year: Reference;
  issue_date: string;
  due_date: string;
  next_due_date: string | null;
  currency: Currency;
  /** Remise déjà déduite du total. */
  discount_minor: number;
  total_minor: number;
  /** Total des avoirs, à déduire du total ; absent d'une réponse ancienne : aucun. */
  credited_minor?: number;
  paid_minor: number;
  balance_minor: number;
  overdue_minor: number;
  overdue: boolean;
  status: "issued" | "partially_paid" | "paid" | "void";
  installments: {
    sequence: number;
    label: string;
    due_date: string;
    amount_minor: number;
    paid_minor: number;
    overdue: boolean;
  }[];
  /** Dates accordées par l'école ; absent d'une réponse ancienne : aucune. */
  payment_plan?: { amount_minor: number; reason: string; granted_at: string } | null;
  credit_notes?: {
    id: string;
    number: string;
    amount_minor: number;
    /** Part déjà payée, rendue en avance à l'élève. */
    released_minor: number;
    reason: string;
    issued_at: string;
  }[];
  /** Frais facturés, remise déduite ; absents d'une réponse ancienne. */
  lines?: {
    id: string;
    description: string;
    unit_amount_minor: number;
    quantity: number;
    discount_minor: number;
    total_minor: number;
  }[];
};

export type Paiement = {
  id: string;
  number: string;
  paid_at: string;
  amount_minor: number;
  currency: Currency;
  method: Reference;
  receipt_id: string | null;
  receipt_number: string | null;
};

export type Remboursement = {
  id: string;
  number: string;
  paid_at: string | null;
  amount_minor: number;
  currency: Currency;
  reason: string;
  /** Numéro du paiement d'origine. */
  payment: string;
};

export type FinancesEnfant = {
  currency_totals: (SoldeDevise & {
    invoiced_minor: number;
    /** Total des avoirs ; absent d'une réponse ancienne : aucun. */
    credited_minor?: number;
    paid_minor: number;
    /** Avance de l'élève, encore à utiliser : sans rapport avec les avoirs. */
    credit_minor: number;
  })[];
  invoices: Facture[];
  payments: Paiement[];
  /** Argent rendu ; absent d'une réponse ancienne. */
  refunds?: Remboursement[];
};
