/** Réponses d'API de l'espace famille, conformes au contrat § 4.12. */

import type {
  Assiduite,
  Bulletin,
  Enfant,
  EmploiDuTemps,
  FinancesEnfant,
  NotesEnfant,
} from "@/features/famille/types";

const CLASSE = { id: "c-1", display_name: "1re Électronique A" };
const ANNEE = { id: "a-2026", name: "2026-2027" };

export const ALINE: Enfant = {
  student: {
    id: "e-aline",
    matricule: "ELV-2026-00001",
    display_name: "Kabila Aline",
    first_name: "Aline",
  },
  class: CLASSE,
  relationship_type: "mother",
  year: ANNEE,
  alerts: {
    absences_30d: 2,
    absent_lessons_30d: 0,
    late_30d: 1,
    unread_report_cards: 1,
    overdue_invoices: 1,
  },
  latest_report_card: {
    id: "b-1",
    type: "periodic",
    period: { id: "p-1", name: "Période 1" },
    percentage: "70.5",
    rank: 3,
    class_size: 28,
    published_at: "2026-11-12T09:00:00Z",
  },
  balances: [{ currency: "USD", balance_minor: 26_000, overdue_minor: 6_000 }],
};

export const CHANTAL: Enfant = {
  student: {
    id: "e-chantal",
    matricule: "ELV-2026-00003",
    display_name: "Ilunga Chantal",
    first_name: "Chantal",
  },
  class: { id: "c-2", display_name: "3e primaire B" },
  relationship_type: "mother",
  year: ANNEE,
  alerts: {
    absences_30d: 0,
    absent_lessons_30d: 0,
    late_30d: 0,
    unread_report_cards: 0,
    overdue_invoices: 0,
  },
  latest_report_card: null,
  balances: [],
};

export const enfants = (...items: Enfant[]) => ({ corps: { items } });

const note = (
  id: string,
  title: string,
  periode: string,
  score: string | null,
  options: { is_absent?: boolean; comment?: string } = {},
) => ({
  id,
  title,
  category: { id: "k-1", name: "Travaux journaliers" },
  period_id: periode,
  date: "2026-10-05",
  score,
  max_score: "20.00",
  is_absent: options.is_absent ?? false,
  comment: options.comment ?? null,
});

export const NOTES: NotesEnfant = {
  periods: [
    { id: "s-1", name: "Semestre 1", status: "open", parent_period_id: null },
    { id: "p-1", name: "Période 1", status: "closed", parent_period_id: "s-1" },
    { id: "p-2", name: "Période 2", status: "open", parent_period_id: "s-1" },
    { id: "p-3", name: "Période 3", status: "planned", parent_period_id: null },
  ],
  subjects: [
    {
      subject: { id: "m-fr", name: "Français" },
      coefficient: "1.00",
      teacher: null,
      evaluations: [note("n-1", "Dictée", "p-1", null, { is_absent: true })],
    },
    {
      subject: { id: "m-math", name: "Mathématiques" },
      coefficient: "2.50",
      teacher: { id: "t-1", display_name: "Kalala Grâce" },
      evaluations: [
        note("n-2", "Devoir", "p-2", "14.50", { comment: "Bon travail" }),
        note("n-3", "Test oral", "p-2", null),
        note("n-4", "Interrogation", "p-1", "9.00"),
      ],
    },
  ],
};

export const BULLETIN: Bulletin = {
  id: "b-1",
  number: "BUL-2026-00001",
  period: { id: "p-1", name: "Période 1" },
  type: "periodic",
  year: ANNEE,
  class: CLASSE,
  percentage: "70.5",
  rank: 3,
  class_size: 28,
  decision: "Réussite",
  published_at: "2026-11-12T09:00:00Z",
  unread: true,
};

const absence = (
  date: string,
  status: Assiduite["records"][number]["status"],
  suite: Partial<Assiduite["records"][number]> = {},
): Assiduite["records"][number] => ({
  date,
  session_type: "daily",
  half_day: null,
  slot_label: null,
  start_time: null,
  subject_name: null,
  status,
  minutes_late: null,
  counted: true,
  ...suite,
});

export const ASSIDUITE: Assiduite = {
  from: "2026-09-07",
  to: "2027-07-02",
  summary: {
    present: 52,
    absent: 2,
    justified: 1,
    late: 1,
    total: 56,
    rate: "94.64",
    absent_lessons: 0,
    justified_lessons: 0,
  },
  records: [
    absence("2026-11-16", "late", {
      session_type: "course",
      start_time: "08:00",
      subject_name: "Mathématiques",
      minutes_late: 12,
    }),
    absence("2026-10-05", "absent", {
      session_type: "half_day",
      half_day: "morning",
    }),
    absence("2026-09-21", "absent_justified"),
    absence("2026-09-14", "absent"),
  ],
};

const cours = (jour: number, debut: string, matiere: string) => ({
  id: `${jour}-${debut}`,
  day_of_week: jour,
  start_time: debut,
  end_time: "08:45",
  subject: { id: matiere, name: matiere },
  teacher: { id: "t-1", display_name: "Kalala Grâce" },
  room: { id: "s-12", name: "Salle 12" },
});

export const HORAIRES: EmploiDuTemps = {
  class: CLASSE,
  entries: [
    cours(1, "08:00", "Mathématiques"),
    cours(3, "08:00", "Français"),
    cours(5, "08:00", "Informatique"),
  ],
  status: "published",
  published_at: "2026-09-03T10:00:00Z",
};

export const FINANCES: FinancesEnfant = {
  currency_totals: [
    {
      currency: "USD",
      invoiced_minor: 30_000,
      paid_minor: 4_000,
      balance_minor: 26_000,
      overdue_minor: 6_000,
      credit_minor: 1_000,
    },
  ],
  invoices: [
    {
      id: "f-1",
      number: "FAC-2026-00012",
      year: ANNEE,
      issue_date: "2026-11-14",
      due_date: "2027-01-13",
      next_due_date: "2026-12-14",
      currency: "USD",
      discount_minor: 3_000,
      total_minor: 30_000,
      paid_minor: 4_000,
      balance_minor: 26_000,
      overdue_minor: 6_000,
      overdue: true,
      status: "partially_paid",
      installments: [
        {
          sequence: 1,
          label: "1re tranche",
          due_date: "2026-12-14",
          amount_minor: 10_000,
          paid_minor: 4_000,
          overdue: true,
        },
        {
          sequence: 2,
          label: "2e tranche",
          due_date: "2027-01-13",
          amount_minor: 20_000,
          paid_minor: 0,
          overdue: false,
        },
      ],
    },
    {
      id: "f-0",
      number: "FAC-2026-00003",
      year: ANNEE,
      issue_date: "2026-09-10",
      due_date: "2026-09-30",
      next_due_date: null,
      currency: "USD",
      discount_minor: 0,
      total_minor: 5_000,
      paid_minor: 0,
      balance_minor: 5_000,
      overdue_minor: 0,
      overdue: false,
      status: "void",
      installments: [],
    },
  ],
  payments: [
    {
      id: "pa-1",
      number: "PAI-2026-00031",
      paid_at: "2026-11-20T08:30:00Z",
      amount_minor: 5_000,
      currency: "USD",
      method: { id: "mm", name: "Espèces" },
      receipt_id: "r-1",
      receipt_number: "REC-2026-00031",
    },
  ],
};
