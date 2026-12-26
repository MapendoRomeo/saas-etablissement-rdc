/** Contrats de `module-assessment` (contrats-modules.md § 4.7). */

export type Reference = { id: string; name: string };
export type ClasseRef = { id: string; display_name: string };
export type EleveRef = { id: string; matricule: string; display_name: string };
export type PersonneRef = { id: string; display_name: string };

/** Travaux journaliers, examen, repêchage. */
export type NatureCategorie = "continuous" | "exam" | "remedial";

export type StatutEvaluation = "draft" | "open" | "closed" | "published";

export type Evaluation = {
  id: string;
  title: string;
  class_subject_id: string;
  class: ClasseRef;
  subject: Reference;
  period: Reference & { status: string };
  category: Reference & { kind: NatureCategorie };
  evaluation_date: string;
  max_score: string;
  weight: string;
  status: StatutEvaluation;
  published_at: string | null;
  /** Publiée, elle compte au bulletin ; les familles la voient seulement si c'est vrai. */
  visible_to_families: boolean;
  hidden_reason: string | null;
  entered_count: number;
  absent_count: number;
  missing_count: number;
  student_count: number;
  editable: boolean;
  version: number;
};

export type Cours = {
  class_subject_id: string;
  class: ClasseRef;
  subject: Reference;
  coefficient: string;
  is_optional: boolean;
  teacher: PersonneRef | null;
  student_count: number;
  can_create: boolean;
};

/** Maximum propre à une période, ou à un semestre pour un examen. */
export type MaximumDePeriode = { period_id: string; max_score: string };

export type CategorieCours = Reference & {
  code: string;
  kind: NatureCategorie;
  max_score: string;
  period_maxima: MaximumDePeriode[];
};

export type PeriodeCours = {
  id: string;
  name: string;
  status: string;
  parent_period_id: string | null;
  start_date: string;
  end_date: string;
  open: boolean;
};

export type DetailCours = Cours & {
  scheme: {
    id: string;
    pass_threshold: string;
    remedial_enabled: boolean;
    categories: CategorieCours[];
  } | null;
  periods: PeriodeCours[];
};

export type NoteEleve = {
  enrollment_id: string;
  student: EleveRef;
  mark_id: string | null;
  score: string | null;
  is_absent: boolean;
  comment: string | null;
  status: string;
  version: number | null;
  updated_at: string | null;
  enrolled: boolean;
  joined_after: boolean;
  /** Repêchage seulement : son pourcentage, s'il est trop haut pour y avoir droit. */
  remedial_closed_at: string | null;
};

export type NoteServeur = {
  mark_id: string;
  enrollment_id: string;
  score: string | null;
  is_absent: boolean;
  comment: string | null;
  status: string;
  version: number;
};

export type LigneTraitee = {
  enrollment_id: string;
  status: "applied" | "unchanged" | "conflict";
  mark: NoteServeur | null;
};

export type GrilleApi = {
  evaluation: Evaluation;
  editable: boolean;
  lock_reason: string | null;
  can_correct: boolean;
  marks: NoteEleve[];
  results?: LigneTraitee[];
  conflict_count?: number;
};

export type LigneEnvoi = {
  enrollment_id: string;
  score: string | null;
  is_absent: boolean;
  /** Absent : inchangé ; nul : effacé. */
  comment?: string | null;
  version?: number;
};

/** Une évaluation du carnet : ses droits de saisie en plus. */
export type ColonneCarnet = Evaluation & { lock_reason: string | null };

export type NoteCarnet = {
  evaluation_id: string;
  mark_id: string;
  score: string | null;
  is_absent: boolean;
  comment: string | null;
  status: string;
  version: number;
};

export type LigneCarnet = {
  enrollment_id: string;
  student: EleveRef;
  joined_on: string;
  marks: NoteCarnet[];
  total: string | null;
  max_total: string | null;
  percentage: string | null;
  missing_marks: number;
};

/** Carnet d'un cours : une période, ses évaluations et tous les élèves. */
export type Carnet = Cours & {
  period: PeriodeCours;
  periods: PeriodeCours[];
  evaluations: ColonneCarnet[];
  students: LigneCarnet[];
  /** Des notes comptées ici ne sont pas encore publiées. */
  provisional: boolean;
};

export type EvaluationIncomplete = {
  id: string;
  title: string;
  evaluation_date: string;
  status: StatutEvaluation;
  class_subject_id: string;
  class: ClasseRef;
  subject: Reference;
  period: Reference & { end_date: string; open: boolean };
  teacher: (PersonneRef & { has_account: boolean }) | null;
  missing_count: number;
  student_count: number;
  reminded_at: string | null;
  reminded_today: boolean;
  can_remind: boolean;
};

export type Revision = {
  id: string;
  old_score: string | null;
  new_score: string | null;
  old_absent: boolean;
  new_absent: boolean;
  old_comment: string | null;
  new_comment: string | null;
  reason: string;
  changed_by: { user_id: string; label: string | null };
  changed_at: string;
};

export type DetailCategorie = {
  category_id: string;
  code: string | null;
  name: string | null;
  kind: NatureCategorie;
  period_id: string | null;
  score: string | null;
  max_score: string;
  counted: boolean;
  evaluation_count: number;
  missing: number;
  absences: number;
};

export type CelluleResultat = {
  class_subject_id: string;
  total: string | null;
  max_total: string | null;
  percentage: string | null;
  passed: boolean | null;
  rank: number | null;
  missing_marks: number;
  absences: number;
  categories: DetailCategorie[] | null;
};

export type StatistiquesResultats = {
  count: number;
  average: string;
  min: string;
  max: string;
  passed: number | null;
  distribution: { from: string; to: string; label: string | null; count: number }[];
} | null;

export type CoursResultats = {
  class_subject_id: string;
  subject: Reference;
  coefficient: string;
  is_optional: boolean;
  teacher: PersonneRef | null;
  pass_threshold: string | null;
  published_count: number;
  pending_count: number;
  warnings: ("SCHEME_MISSING" | "NO_PUBLISHED_EVALUATION" | "PENDING_EVALUATIONS")[];
  stats: StatistiquesResultats;
};

export type EleveResultats = {
  enrollment_id: string;
  student: EleveRef;
  percentage: string | null;
  weighted_points: string | null;
  weighted_max: string | null;
  rank: number | null;
  missing_marks: number;
  courses_without_result: number;
  results: CelluleResultat[];
};

export type Resultats = {
  class: ClasseRef;
  period: Reference & { status: string; period_type: string };
  periods: Reference[];
  computed_at: string | null;
  stale: boolean;
  /** Toute la classe : total général et place compris. */
  full_class: boolean;
  student_count: number;
  ranked_count: number | null;
  missing_marks: number;
  stats: StatistiquesResultats;
  courses: CoursResultats[];
  students: EleveResultats[];
};

export type Categorie = {
  id: string;
  code: string;
  name: string;
  kind: NatureCategorie;
  sequence: number;
  active: boolean;
  used: boolean;
  version: number;
};

export type ModeleMaxima = "10_10_20_40" | "20_20_40_80" | "custom";

export type Bareme = {
  id: string;
  grade: Reference;
  section: Reference | null;
  subject: Reference | null;
  pass_threshold: string;
  maxima_scheme: ModeleMaxima;
  absence_rule: "exclude" | "zero";
  remedial_enabled: boolean;
  remedial_rule: "best" | "replace";
  /** Le repêchage s'ouvre en dessous de ce pourcentage ; `null` : à tous. */
  remedial_max_percentage: string | null;
  active: boolean;
  categories: {
    category_id: string;
    code: string;
    name: string;
    kind: NatureCategorie;
    max_score: string;
    /** Périodes où le maximum diffère ; ailleurs, `max_score`. */
    period_maxima: MaximumDePeriode[];
  }[];
  locked: boolean;
  /** Où des notes sont publiées : ce maximum-là ne change plus. */
  used_maxima: { category_id: string; period_id: string }[];
  version: number;
};

export type Appreciation = {
  id?: string;
  min_percentage: string;
  max_percentage: string;
  label: string;
};

export type Echelle = { items: Appreciation[]; version: number };

export type RegleDecision = {
  id: string;
  grade: Reference | null;
  section: Reference | null;
  name: string;
  pass_percentage: string;
  conditions: {
    min_subject_percentage?: string;
    max_failed_subjects?: number;
    conditional_min_percentage?: string;
  };
  decision_labels: { passed: string; failed: string; conditional?: string };
  active: boolean;
  version: number;
};

export type Liste<T> = { items: T[] };
