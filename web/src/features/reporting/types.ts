/** Contrats de `GET /reports/dashboard`, `/reports/{rapport}` et `/reports/exports`. */

import type { Currency } from "@/lib/format";
import type { StatutAnnee } from "@/lib/session/types";

export type Montant = { currency: Currency; amount_minor: number };

export type AnneeRapport = {
  id: string;
  name: string;
  status: StatutAnnee;
  start_date: string;
  end_date: string;
};

/* — Accueil — */

/** À qui l'accueil s'adresse ; déduit des permissions par l'API. */
export type VueAccueil =
  | "management"
  | "finance"
  | "teacher"
  | "attendance"
  | "family"
  | "basic";

export type ActionATraiter = {
  code: string;
  priority: "high" | "normal";
  title: string;
  detail: string | null;
  count: number;
  href: string;
};

export type MontantIndicateur = Montant & {
  /** Part déjà réglée, en pour cent. */
  rate?: string | null;
  overdue_minor?: number;
};

export type Indicateur = {
  code: string;
  label: string;
  period: string | null;
  definition: string;
  href: string;
  details: string[];
} & (
  | { type: "integer"; value: number | null }
  | { type: "percent"; value: string | null }
  | { type: "money"; amounts: MontantIndicateur[]; equivalents?: Montant[] }
);

export type GraphiqueAccueil = {
  code: "collections" | "attendance";
  points: { from: string; to: string; value: number | string | null }[];
  definition: string;
  href: string;
} & ({ type: "money"; currency: Currency } | { type: "percent" });

export type EtatAppel = "done" | "open" | "missing";
type RefClasse = { id: string; display_name: string };

export type Journee = {
  date: string;
  courses: {
    slot_id: string;
    start_time: string;
    end_time: string;
    class: RefClasse;
    subject: string;
    room: string | null;
    /** Nom de la personne remplacée aujourd'hui. */
    replaces?: string | null;
    attendance: EtatAppel;
  }[];
  classes: {
    class: RefClasse;
    is_homeroom: boolean;
    student_count: number;
    attendance: EtatAppel;
  }[];
  evaluations: {
    id: string;
    title: string;
    class: string;
    subject: string;
    missing: number;
    href: string;
  }[];
  evaluations_total: number;
};

export type CaisseDuJour = {
  date: string;
  by_method: {
    method: string;
    currency: Currency;
    count: number;
    amount_minor: number;
    base_currency: Currency;
    base_amount_minor: number;
  }[];
  sessions: {
    id: string;
    register: string;
    currency: Currency;
    cashier: string | null;
    opened_at: string;
    /** Ouverte un jour précédent : elle aurait dû être clôturée. */
    overdue: boolean;
  }[];
  exchange_rate: {
    from: Currency;
    to: Currency;
    rate: string;
    effective_at: string;
  } | null;
};

export type DonneesAccueil = {
  view: VueAccueil;
  user_name: string | null;
  generated_at: string;
  today: string;
  year: AnneeRapport;
  base_currency: Currency;
  period: { id: string; name: string; end_date: string; status: string } | null;
  actions: ActionATraiter[];
  indicators: Indicateur[];
  chart: GraphiqueAccueil | null;
  day: Journee | null;
  cash: CaisseDuJour | null;
};

/* — Rapports — */

export type CodeRapport =
  | "enrollments"
  | "attendance"
  | "results"
  | "finance"
  | "staff"
  | "payroll";

export type NatureColonne =
  | "text"
  | "integer"
  | "percent"
  | "decimal"
  | "money"
  | "rate"
  | "date"
  | "month";

export type ColonneRapport = {
  key: string;
  label: string;
  type: NatureColonne;
};

export type ValeurRapport = string | number | Montant | null;

export type LigneRapport = {
  values: Record<string, ValeurRapport>;
  href: string | null;
};

export type TableauDeRapport = {
  code: string;
  title: string;
  columns: ColonneRapport[];
  rows: LigneRapport[];
  totals: LigneRapport[];
  /** Colonnes à dessiner, quand un graphique éclaire le tableau. */
  chart: { x: string; y: string } | null;
  /**
   * Page lue d'une longue liste ; `null` quand le tableau est entier.
   * `parameter` : le paramètre qui tourne sa page, propre à chaque tableau.
   */
  page: {
    parameter: string;
    page: number;
    page_size: number;
    total: number;
  } | null;
};

type Choix = { id: string; name: string };

export type Rapport = {
  report: CodeRapport;
  title: string;
  school: string;
  year: AnneeRapport;
  generated_at: string;
  /** Filtres appliqués, en clair. */
  filters: string[];
  tables: TableauDeRapport[];
  /** Listes nominatives et journaux, seulement à l'export. */
  lists: { code: string; title: string }[];
  definitions: { term: string; text: string }[];
  notices: string[];
  options: {
    classes?: Choix[];
    periods?: Choix[];
    payment_methods?: Choix[];
    runs?: Choix[];
    employees?: Choix[];
    functions?: string[];
  };
  export: { allowed: boolean; max_rows: Record<FormatExport, number> };
};

export type FormatExport = "pdf" | "xlsx" | "csv";

export type ExportRapport = {
  id: string;
  report: CodeRapport;
  /** Tableau demandé ; `null` pour le rapport entier. */
  table: string | null;
  format: FormatExport;
  filters: Record<string, string>;
  status: "queued" | "running" | "completed" | "failed" | "expired";
  row_count: number | null;
  size_bytes: number | null;
  /** Raison d'un échec, en clair. */
  error: string | null;
  requested_at: string;
  /** `null` pour un export remis aussitôt : rien n'est gardé. */
  expires_at: string | null;
  downloadable: boolean;
};
