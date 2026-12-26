/** Formes JSON du module finance (contrats-modules.md § 4.9). */

import type { Currency } from "@/lib/format";
import type { PageApi } from "@/lib/api/requetes";

export type EleveRef = { id: string; matricule: string; display_name: string };
export type ClasseRef = { id: string; display_name: string };
export type Auteur = { user_id: string; label: string } | null;
export type Reference = { id: string; name: string } | null;
export type Niveau = "maternelle" | "primaire" | "secondaire";

/** Année d'une écriture ; `status` manque dans une réponse ancienne. */
export type AnneeEcriture = { id: string; name: string; status?: string };

export type TotauxDevise = {
  currency: Currency;
  invoiced_minor: number;
  /** Avoirs émis sur ces factures ; absent d'une réponse ancienne : aucun. */
  credited_minor?: number;
  paid_minor: number;
  balance_minor: number;
  overdue_minor: number;
};

export type TauxChange = {
  id: string;
  from_currency: Currency;
  to_currency: Currency;
  rate: string;
  effective_at: string;
  source: string;
  version: number;
  status: "draft" | "validated" | "locked";
  is_current: boolean;
  entered_by: Auteur;
  validated_by: Auteur;
  validated_at: string | null;
};

/** Aucun taux en vigueur : `id` et `rate` sont `null`. */
export type TauxEnVigueur = Pick<TauxChange, "effective_at"> & {
  id: string | null;
  rate: string | null;
};

export type TypeFrais =
  | "tuition"
  | "registration"
  | "exam"
  | "transport"
  | "uniform"
  | "canteen"
  | "activity"
  | "other";

export type CritereFrais = {
  class: ClasseRef | null;
  /** Absent d'une version de frais rangée avant ce critère. */
  level?: Niveau | null;
  grade: Reference;
  section: Reference;
  student_category: Reference;
  campus: Reference;
};

export type EcheanceFrais = {
  sequence: number;
  label: string;
  due_date: string;
  amount_minor: number;
};

export type Frais = {
  id: string;
  academic_year_id: string;
  code: string;
  name: string;
  fee_type: TypeFrais;
  amount_minor: number;
  currency: Currency;
  mandatory: boolean;
  active: boolean;
  version: number;
  applicabilities: CritereFrais[];
  installments: EcheanceFrais[];
  /** Absent pour une famille, comme l'historique des versions. */
  used_by_invoices?: number;
};

/** État d'un frais, rangé quand une modification l'a remplacé. */
export type VersionFrais = {
  version: number;
  content: Omit<
    Frais,
    "id" | "academic_year_id" | "version" | "used_by_invoices"
  >;
  changed_by: Auteur;
  changed_at: string;
};

export type NatureRemise = "reduction" | "exemption" | "scholarship";

export type Remise = {
  id: string;
  /** Absente d'une réponse ancienne : une réduction. */
  nature?: NatureRemise;
  student: EleveRef;
  class: ClasseRef | null;
  year: { id: string; name: string };
  fee: Reference;
  discount_type: "percentage" | "fixed";
  percentage: string | null;
  amount_minor: number | null;
  currency: Currency | null;
  remaining_minor: number | null;
  applied: { currency: Currency; amount_minor: number; invoice_count: number }[];
  reason: string;
  status: "pending" | "approved" | "rejected";
  /** Absents pour une famille, comme qui a décidé. */
  requested_by: Auteur;
  decided_by: Auteur;
  decided_at: string | null;
  /** Mot écrit à la famille avec la décision. */
  decision_note: string | null;
  created_at: string;
};

export type StatutFacture =
  | "draft"
  | "issued"
  | "partially_paid"
  | "paid"
  | "void";

export type Facture = {
  id: string;
  number: string | null;
  student: EleveRef;
  class: ClasseRef;
  year: AnneeEcriture;
  issue_date: string | null;
  due_date: string | null;
  next_due_date: string | null;
  currency: Currency;
  subtotal_minor: number;
  discount_minor: number;
  total_minor: number;
  /** Total des avoirs ; absent d'une réponse ancienne : aucun. */
  credited_minor?: number;
  paid_minor: number;
  balance_minor: number;
  overdue_minor: number;
  overdue: boolean;
  status: StatutFacture;
  void_reason: string | null;
  voided_at: string | null;
  created_at: string;
  version: number;
};

export type LigneFacture = {
  id: string;
  description: string;
  quantity: number;
  unit_amount_minor: number;
  discount_minor: number;
  total_minor: number;
  /** Dernière échéance du frais, à défaut celle de la facture. */
  due_date: string | null;
  discounts: {
    discount_id: string;
    amount_minor: number;
    percentage: string | null;
    nature?: NatureRemise;
    reason: string;
  }[];
};

export type EcheanceFacture = {
  sequence: number;
  label: string;
  due_date: string;
  amount_minor: number;
  paid_minor: number;
  overdue: boolean;
};

/** Dates de paiement accordées à une famille, à la place de celles des frais. */
export type Echeancier = {
  /** Reste à payer réparti le jour de l'accord. */
  amount_minor: number;
  reason: string;
  granted_at: string;
  /** Absent pour une famille. */
  granted_by?: Auteur;
};

export type EncaissementFacture = {
  payment_id: string;
  number: string;
  paid_at: string;
  method: string;
  amount_invoice_minor: number;
  amount_payment_minor: number;
  currency: Currency;
  exchange_rate: string | null;
  reversed_at: string | null;
};

export type Avoir = {
  id: string;
  number: string;
  amount_minor: number;
  /** Part déjà payée que l'avoir a rendue à l'élève, en crédit. */
  released_minor: number;
  reason: string;
  issued_at: string;
  issued_by?: Auteur;
};

/** Rappel envoyé aux parents d'une facture en retard. */
export type Relance = {
  id: string;
  sent_at: string;
  sent_by: Auteur;
  recipients: number;
};

export type ResultatRelance = {
  reminded_invoices: number;
  reminded_students: number;
  accounts: number;
  skipped: {
    invoice: { id: string; number: string };
    student: { id: string; display_name: string };
    reason: "not_overdue" | "too_soon" | "no_account";
  }[];
};

/** Réglages de l'école : textes imprimés et accord des grosses dépenses. */
export type ReglagesFinances = {
  payment_terms: string | null;
  bank_details: string | null;
  footer: string | null;
  /** Dans `base_currency` ; `null` : une seule approbation suffit. */
  expense_threshold_minor: number | null;
  base_currency: Currency;
  expense_managers: number;
  version: number;
};

export type FactureDetaillee = Facture & {
  /** Absentes pour une famille, comme les auteurs. */
  reminders?: Relance[];
  lines: LigneFacture[];
  /** Échéances en vigueur : celles de l'échéancier accordé, sinon des frais. */
  installments: EcheanceFacture[];
  /** Absent d'une réponse ancienne : aucun. */
  payment_plan?: Echeancier | null;
  payments: EncaissementFacture[];
  credit_notes?: Avoir[];
  created_by?: Auteur;
  issued_by?: Auteur;
  voided_by?: Auteur;
};

export type PageFactures = PageApi<Facture> & {
  totals: {
    currency: Currency;
    invoice_count: number;
    total_minor: number;
    balance_minor: number;
    overdue_minor: number;
  }[];
};

export type SoldeEleve = {
  student: EleveRef;
  class: ClasseRef | null;
  level: Niveau | null;
  oldest_due_date: string | null;
  last_reminder_at: string | null;
  currency_totals: TotauxDevise[];
};

export type PageSoldes = PageApi<SoldeEleve> & {
  /** Toute la liste filtrée, pas seulement la page. */
  totals: { currency: Currency; balance_minor: number; overdue_minor: number }[];
};

export type TotalLot = {
  currency: Currency;
  invoice_count: number;
  total_minor: number;
};

type ResumeLot = {
  scope_label: string;
  student_count: number;
  to_invoice_count: number;
  up_to_date_count: number;
  no_fee_count: number;
  totals: TotalLot[];
};

export type ProjetFacture = {
  currency: Currency;
  subtotal_minor: number;
  discount_minor: number;
  total_minor: number;
  due_date: string;
  lines: { fee_id: string; description: string; total_minor: number }[];
};

export type EleveApercu = {
  enrollment_id: string;
  student: EleveRef;
  class: ClasseRef;
  status: "to_invoice" | "up_to_date" | "no_fee";
  invoices: ProjetFacture[];
};

export type ApercuLot = ResumeLot & { students: EleveApercu[] };
export type ResultatLot = ResumeLot & {
  created_count: number;
  issued: boolean;
  invoices: { id: string; number: string | null }[];
};

export type OperationRecente = {
  kind:
    | "invoice_issued"
    | "invoice_voided"
    | "payment_recorded"
    | "payment_reversed";
  id: string;
  number: string | null;
  count: number;
  student_name: string | null;
  class_name: string | null;
  amount_minor: number;
  currency: Currency;
  occurred_at: string;
  actor: Auteur;
};

export type SyntheseFinances = {
  date: string;
  currency_totals: (TotauxDevise & {
    open_invoices: number;
    overdue_invoices: number;
  })[];
  overdue_students: number;
  current_rate: TauxChange | null;
  pending: {
    draft_invoices: number;
    pending_discounts: number;
    draft_rates: number;
  } | null;
  recent: OperationRecente[];
};
