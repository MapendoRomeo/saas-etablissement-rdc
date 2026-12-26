/** Formes de l'API `/report-cards` (contrats § 4.8). */

export type StatutBulletin =
  | "draft"
  | "generated"
  | "reviewed"
  | "published"
  | "amended";
export type GenreBulletin = "periodic" | "semester" | "annual";

export type Reference = { id: string; name: string };
export type RefEleve = { id: string; matricule: string; display_name: string };

export type Bulletin = {
  id: string;
  number: string;
  type: GenreBulletin;
  revision: number;
  status: StatutBulletin;
  supersedes_id: string | null;
  amendment_reason: string | null;
  /** Version que les familles lisent encore pendant qu'un avenant se prépare. */
  published_id: string | null;
  enrollment_id: string;
  student: RefEleve;
  class: { id: string; display_name: string };
  period: Reference | null;
  year: Reference;
  percentage: string;
  rank: number | null;
  class_size: number;
  decision: string | null;
  conduct: string | null;
  application: string | null;
  missing_marks: number;
  ungraded_subjects: number;
  generated_at: string;
  reviewed_at: string | null;
  published_at: string | null;
  version: number;
};

export type Controle = {
  code: string;
  message: string;
  count: number;
  href: string | null;
  students: RefEleve[];
};

export type Controles = {
  type: GenreBulletin;
  can_generate: boolean;
  can_publish: boolean;
  period_open: boolean;
  blocking: Controle[];
  warnings: Controle[];
  summary: {
    student_count: number;
    subject_count: number;
    with_result: number;
    generated: number;
    reviewed: number;
    published: number;
  };
};

export type ResumeGeneration = {
  created: number;
  updated: number;
  unchanged: number;
  already_published: number;
  without_result: RefEleve[];
  provisional: boolean;
};

export type Total = { points: string; max: string; percentage: string };

export type ColonneNotes = {
  kind: "continuous" | "exam" | "remedial";
  label: string;
  category: string;
  category_id: string;
  period_id: string | null;
};

export type CaseNote = {
  score: string | null;
  max: string;
  counted: boolean;
  missing: number;
};

export type LigneCours = {
  class_subject_id: string;
  name: string;
  is_optional: boolean;
  coefficient: string;
  cells: (CaseNote | null)[];
  result: {
    total: string;
    max: string;
    percentage: string;
    weighted_points: string;
    weighted_max: string;
    rank: number | null;
    appreciation: string | null;
  } | null;
  missing_marks: number;
};

export type BlocNotes = {
  period: Reference;
  columns: ColonneNotes[];
  subjects: LigneCours[];
  total: Total | null;
};

export type RegleDecision = {
  name: string;
  pass_percentage: string;
  conditions: {
    min_subject_percentage?: string;
    max_failed_subjects?: number;
    conditional_min_percentage?: string;
  };
  labels: { passed: string; failed: string; conditional?: string };
};

/** Contenu figé du bulletin : l'aperçu n'utilise rien d'autre. */
export type Instantane = {
  format_code: string;
  template_version: number;
  /** Empreinte du modèle ; absente d'un bulletin composé avant elle. */
  template_checksum?: string;
  /** Sens du papier, seulement s'il n'est pas en portrait. */
  orientation?: "landscape";
  /** La photo du jour de l'élève s'imprime près de son identité. */
  student_photo?: boolean;
  type: GenreBulletin;
  number: string;
  revision: number;
  amendment: {
    supersedes_id: string;
    supersedes_number: string;
    reason: string;
  } | null;
  ministry: string;
  school: {
    name: string;
    code: string | null;
    approval_number: string | null;
    education_province: string | null;
    district: string | null;
    commune: string | null;
    address: string | null;
    phone: string | null;
    email: string | null;
  };
  year: Reference;
  period: (Reference & { start_date: string; end_date: string }) | null;
  class: {
    id: string;
    display_name: string;
    level: string;
    grade: string;
    section: string | null;
    homeroom_teacher: string | null;
  };
  class_size: number;
  student: RefEleve & {
    permit_number: string | null;
    gender: "M" | "F" | null;
    birth_date: string | null;
    birth_place: string | null;
  };
  blocks: BlocNotes[];
  result: Total & {
    rank: number | null;
    ranked_count: number;
    appreciation: string | null;
    subject_count: number;
    missing_marks: number;
    ungraded_subjects: number;
  };
  annual: {
    rule: "annual_weighted_percentage" | "average_semester_percentages";
    semesters: { period_id: string; name: string; percentage: string | null }[];
  } | null;
  rules: { formula: string; show_rank: boolean };
  decision: {
    rule: RegleDecision;
    outcome: "passed" | "conditional" | "failed";
    label: string;
    failed_subjects: number;
  } | null;
  /** Sur les pourcentages de la classe ; absentes si personne n'a de résultat. */
  statistics?: { average: string; minimum: string; maximum: string } | null;
  attendance: {
    absent: number;
    justified: number;
    late: number;
    calls: number;
    /** Part des absences qui sont des cours manqués ; absente si elle est nulle. */
    absent_lessons?: number;
    justified_lessons?: number;
  };
  conduct: string | null;
  application: string | null;
  signatures: {
    title: string;
    name: string | null;
    image_id?: string;
    /** La case porte une date. */
    dated?: boolean;
  }[];
  footer_note: string | null;
  issued_on: string;
  /** Mène à la page publique de vérification ; posé à la publication. */
  verification_code?: string;
};

/** Ce que la page publique de vérification dit d'un bulletin. */
export type BulletinVerifie = {
  status: "authentic" | "amended";
  school: string;
  year: string;
  period: string;
  class: string;
  number: string;
  issued_on: string;
  percentage: string;
  student_initials: string;
};

export type VersionBulletin = {
  id: string;
  number: string;
  revision: number;
  status: StatutBulletin;
  amendment_reason: string | null;
  generated_at: string;
  published_at: string | null;
};

export type DetailBulletin = Bulletin & {
  checksum: string;
  checksum_valid: boolean;
  snapshot: Instantane;
  versions: VersionBulletin[];
  actions: {
    appraise: boolean;
    review: boolean;
    publish: boolean;
    amend: boolean;
  };
};

export type Echelon = { code: string; label: string };

export type Modele = {
  id: string | null;
  format_code: string;
  name: string;
  template_version: number;
  annual_aggregation: "annual_weighted_percentage" | "average_semester_percentages";
  settings: {
    ministry: string;
    head_title: string;
    head_name: string | null;
    parent_signature: boolean;
    show_rank: boolean;
    show_interim_decision: boolean;
    conduct_scale: Echelon[];
    application_scale: Echelon[];
    footer_note: string | null;
    /** Cours obligatoire sans aucune note : l'exclure, ou refuser la publication. */
    ungraded_subjects: "exclude" | "block";
    annual_landscape: boolean;
    verification_code: boolean;
    student_photo: boolean;
  };
  used_at: string | null;
  version: number;
};

/** Un élève de la grille de conduite ; sans bulletin, rien ne s'y saisit encore. */
export type LigneConduite = {
  id: string | null;
  enrollment_id: string;
  student: RefEleve;
  status: StatutBulletin | null;
  conduct: string | null;
  application: string | null;
  version: number | null;
  editable: boolean;
};

export type GrilleConduite = {
  class: { id: string; display_name: string };
  year: Reference;
  period: Reference | null;
  conduct_scale: Echelon[];
  application_scale: Echelon[];
  not_generated: number;
  total: number;
  items: LigneConduite[];
};
